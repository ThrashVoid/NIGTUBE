precision highp float;
in vec2 uv;
out vec4 color;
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

void main() {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  float aspect = u_size.x / u_size.y;
  vec2 c = (q - 0.5) * vec2(aspect, 1.0);
  float t = u_time;
  vec3 out_color = vec3(0.0);
  float shown = 0.0;

  if (u_cover > 0.001) {
    // It starts as large as a cover in a player, and grows past the window's edges.
    float open = u_open;
    float reach = max(aspect, 1.0);
    vec2 half_size = mix(vec2(0.17), vec2(aspect, 1.0) * 0.5 + 0.30, open);
    vec2 past = abs(c + vec2(0.0, 0.05 * (1.0 - open))) - half_size;
    float soft = mix(0.012, 0.30, smoothstep(0.0, 0.5, open));
    shown = 1.0 - smoothstep(-soft, 0.0, max(past.x, past.y));

    if (shown > 0.0) {
      // The view wanders over the picture, leans in and out, and moves a little with the beat.
      float full = mix(0.90, 1.08, 0.5 + 0.5 * sin(t * 0.17)) * max(1.25, reach);
      float zoom = mix(0.34, full, open) * (1.0 + 0.016 * u_beat);
      float lean = 0.045 * sin(t * 0.083 + 1.0) * open;
      vec2 r = vec2(c.x * cos(lean) - c.y * sin(lean), c.x * sin(lean) + c.y * cos(lean));
      vec2 st = 0.5 + r / zoom + open * vec2(0.05 * sin(t * 0.21) + 0.02 * sin(t * 0.47), 0.15 * sin(t * 0.29 + 0.8) + 0.02 * cos(t * 0.53));

      // Slow currents bend it, as water does.
      vec2 flow = vec2(cloud(c * 1.7 + vec2(t * 0.11, -t * 0.07)), cloud(c * 1.7 + vec2(-t * 0.08, t * 0.10) + 19.7)) - 0.5;
      vec2 ripple = vec2(noise(c * vec2(5.0, 13.0) + flow * 3.0 + vec2(t * 0.55, t * 0.2)), noise(c * vec2(4.0, 11.0) + flow * 3.0 + vec2(-t * 0.35, t * 0.62) + 5.1)) - 0.5;
      st += open * (flow * 0.030 + ripple * vec2(0.014, 0.008) * (1.0 + 0.8 * u_beat));

      // It is sharp in some places and runs into long curtains of colour in others, which
      // wander too. Past the picture's own edges, where it is mirrored, it always does.
      float curtain = 0.85 * smoothstep(0.40, 0.95, noise(c * vec2(0.9, 0.8) + flow * 0.5 + vec2(t * 0.060, t * 0.085)) * 0.8 + ripple.x * 0.18 + 0.16 * q.y);
      curtain = max(curtain, u_soft);
      vec2 beyond = max(abs(st - 0.5) - 0.5, 0.0);
      curtain = clamp(max(curtain, 0.7 * smoothstep(0.0, 0.45, max(beyond.x, beyond.y))) * open + (1.0 - open) * open * 2.0, 0.0, 1.0);

      float turn = u_mix >= 0.999 ? 1.0 : smoothstep(0.0, 0.35, u_mix * 1.35 - cloud(c * 2.3 + 3.0));
      vec3 art = look(st, 0.0, turn);
      if (curtain > 0.003) {
        vec3 sum = vec3(0.0);
        float jitter = hash(gl_FragCoord.xy * 0.37) - 0.5;
        for (int i = 0; i < 9; i++) {
          float d = (float(i) - 4.0 + jitter) / 4.0;
          sum += look(st + vec2(d * 0.012 * sin(float(i) * 2.4), d * (0.30 + 0.25 * u_soft)) * curtain, 1.2 + curtain * 3.0 + u_soft * 0.8, turn);
        }
        art = mix(art, sum / 9.0, smoothstep(0.0, 0.8, curtain));
      }

      // A little richer.
      float grey = dot(art, vec3(0.299, 0.587, 0.114));
      art = max(mix(vec3(grey), art, 1.15), 0.0);
      vec3 lin = pow(art, vec3(mix(2.2, 2.45, open)));
      // Smoke that the light falls through drifts over it.
      float smoke = cloud(vec2(c.x * 0.9, c.y * 1.9) + flow * 2.4 + vec2(-t * 0.09, t * 0.05));
      smoke = smoothstep(0.50, 0.95, smoke);
      lin += pow(mix(u_first, vec3(1.0), 0.25), vec3(2.2)) * smoke * 0.16 * open;
      lin *= 1.0 + 0.28 * u_beat * open;
      // Exposed like a photograph: a bright cover as a whole is taken down, a dark one is left.
      vec3 mean = pow(look(vec2(0.5), 12.0, turn), vec3(2.2));
      float usual = dot(mean, vec3(0.2126, 0.7152, 0.0722));
      lin *= mix(1.0, clamp(0.105 / max(usual, 0.001), 0.30, 1.15), open);
      float l = dot(lin, vec3(0.2126, 0.7152, 0.0722));
      lin /= 1.0 + max(l - 0.22, 0.0) / 0.40 * open;
      // Darker towards the edges, at the foot where small text is, and behind the words.
      vec2 v = abs(q - 0.5) * 2.0;
      float dark = 1.0 - 0.62 * smoothstep(0.55, 1.05, length(v * vec2(0.86, 0.78)));
      dark *= 1.0 - 0.72 * smoothstep(0.80, 1.0, q.y);
      dark *= 1.0 - 0.45 * smoothstep(0.14, 0.0, q.y);
      dark *= 1.0 - 0.22 * exp(-dot(c * vec2(0.9, 1.9), c * vec2(0.9, 1.9)) * 4.0);
      out_color = pow(max(lin * mix(1.0, dark, open), 0.0), vec3(1.0 / 2.2));
      float grain = hash(gl_FragCoord.xy + fract(t) * 61.0) - 0.5;
      out_color += grain * 0.010;
    }
    shown *= u_cover;
  }

  vec3 sum_color = out_color * shown;
  float cover = shown;

  if (u_edge > 0.001) {
    // How far this is from the window's edge, and where along it, from 0 to 1.
    vec2 p = q * u_size;
    vec2 h = u_size * 0.5;
    vec2 near = h - abs(p - h);
    vec2 e = 12.0 - near;
    float d = 12.0 - min(max(e.x, e.y), 0.0) - length(max(e, 0.0));
    float along = atan(c.y, c.x / aspect) / 6.2831853;
    // Two lights run around, one after the other, and the whole edge breathes.
    float a = 0.5 + 0.5 * cos(6.2831853 * (along - t * 0.115));
    float b = 0.5 + 0.5 * cos(6.2831853 * (along * 2.0 + t * 0.085) + 1.3);
    float run = clamp(pow(a, 3.0) + 0.55 * pow(b, 5.0), 0.0, 1.2);
    float strength = 0.09 + 0.62 * run + 0.55 * u_beat * (0.45 + 0.55 * run);
    float swell = noise(vec2(along * 26.0 + t * 0.5, t * 0.8));
    float wide = mix(9.0, 30.0, run * 0.6 + u_beat * 0.4) * (0.65 + 0.8 * swell);
    vec2 close = exp(-near / wide), far = exp(-near / (wide * 3.4));
    // Two edges that meet shine into the corner together.
    float light = ((close.x + close.y - close.x * close.y) * 0.55 + exp(-max(d, 0.0) / 2.2) * 0.75 + (far.x + far.y - far.x * far.y) * 0.17) * strength;
    vec3 tone = mix(mix(u_first, u_second, 0.5 + 0.5 * sin(6.2831853 * along + t * 0.21)), vec3(1.0), 0.34 + 0.4 * exp(-d / 3.0));
    sum_color += tone * light * u_edge;
  }
  color = vec4(sum_color, cover) * u_alpha;
}
