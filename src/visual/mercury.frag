// A drop of liquid metal that floats before the cover and mirrors it. The music pushes waves
// and spikes out of it.
float wobble(vec3 n) {
  float t = u_time;
  float slow = sin(n.x * 2.1 + t * 0.9) * sin(n.y * 2.6 - t * 0.7) * sin(n.z * 2.3 + t * 0.8);
  float fine = sin(n.x * 5.2 - t * 1.3 + 1.7 * n.z) * sin(n.y * 5.7 + t * 1.1) * sin(n.z * 4.9 - t * 1.2 + 1.3 * n.y);
  return slow * (0.10 + 0.20 * u_low) + fine * (0.025 + 0.20 * u_mid);
}
// Spikes stand on a net of even points, as in a magnet's field: where each is, and how far
// its pitch pushes it out.
const int COUNT = 84;
vec4 net[COUNT];
void magnet() {
  float slant = u_time * 0.16, c = cos(slant), s = sin(slant);
  for (int i = 0; i < COUNT; i++) {
    float k = float(i) + 0.5;
    float y = 1.0 - 2.0 * k / float(COUNT);
    float r = sqrt(max(1.0 - y * y, 0.0)), a = k * 2.3999632;
    vec3 at = vec3(r * cos(a), y, r * sin(a));
    at.xz = mat2(c, sin(slant), -s, c) * at.xz;
    net[i] = vec4(at, smoothstep(0.25, 1.05, heard(0.04 + 0.86 * fract(k * 0.618034), 0.0)));
  }
}
float spikes(vec3 n) {
  float sum = 0.0;
  int k = int((1.0 - n.y) * 0.5 * float(COUNT));
  for (int i = max(k - 13, 0); i <= min(k + 13, COUNT - 1); i++) {
    float away = 2.0 - 2.0 * dot(n, net[i].xyz);
    if (away > 0.092) continue;
    // Wide at the foot, where neighbours run into each other, and a fine round tip.
    float one = exp(-(sqrt(away + 0.0016) - 0.04) * 9.0) * (1.0 - smoothstep(0.035, 0.092, away)) * net[i].w;
    sum += one * one * one;
  }
  return pow(sum + 1e-7, 0.3333) - 0.0046;
}
float drop(vec3 q) {
  float r = length(q);
  vec3 n = q / max(r, 0.001);
  return (r - 0.74 - 0.05 * u_beat - wobble(n) - 0.50 * spikes(n)) * 0.36;
}
// What the metal sees: the cover bent around it, a window of light above, and the dark below.
vec3 around(vec3 d, float level) {
  vec2 st = vec2(0.5 + 0.46 * d.x * (1.25 - 0.25 * d.x * d.x), 0.5 - 0.47 * d.y);
  vec3 art = u_has > 0.5 ? cover(st, level) : mix(tone(u_first, 0.3), tone(u_third, 0.3), st.y);
  art *= 0.75 + 0.55 * smoothstep(-0.6, 0.7, d.y);
  float lamp = smoothstep(0.88, 0.985, dot(d, normalize(vec3(-0.55, 0.72, 0.42))));
  float strip = smoothstep(0.10, 0.02, abs(d.x - 0.62)) * smoothstep(-0.55, 0.0, d.y) * smoothstep(0.95, 0.5, d.y);
  return art * 1.05 + vec3(2.1) * lamp + mix(tone(u_first, 0.5), vec3(0.8), 0.45) * strip * 1.25;
}
void main() {
  float aspect = u_size.x / u_size.y;
  vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
  // Behind it the cover hangs out of focus.
  vec2 st = vec2(uv.x - 0.5, 0.5 - uv.y) * vec2(min(aspect, 1.9), 1.0) * 0.50 + 0.5 + 0.02 * vec2(sin(u_time * 0.13), cos(u_time * 0.11));
  vec3 back = vec3(0.0);
  for (int i = 0; i < 6; i++) { float a = float(i) * 1.0472 + hash(gl_FragCoord.xy) * 1.0; back += u_has > 0.5 ? cover(st + 0.035 * vec2(cos(a), sin(a)), 5.0) : tone(u_second, 0.12); }
  back /= 6.0;
  float bright = dot(back, vec3(0.2126, 0.7152, 0.0722));
  back *= 0.20 / max(bright, 0.14) * (0.45 + 0.30 * u_beat);
  back *= 1.0 - 0.62 * smoothstep(0.25, 1.1, length(p));
  vec3 eye = vec3(0.0, 0.0, 4.35), ray = normalize(vec3(p * 1.02, -1.55));
  float middle = dot(-eye, ray);
  float miss = length(eye + ray * middle);
  vec3 light = back * (1.0 - 0.45 * exp(-max(miss - 0.85, 0.0) * 3.5));
  const float REACH = 1.62;
  if (miss < REACH) {
    magnet();
    float half_way = sqrt(REACH * REACH - miss * miss);
    float s = middle - half_way, end = middle + half_way * 0.8;
    float d = 1.0, closest = 1.0;
    for (int i = 0; i < 84; i++) {
      d = drop(eye + ray * s);
      closest = min(closest, d);
      if (d < 0.0016 || s > end) break;
      s += d;
    }
    if (d < 0.006 && s <= end) {
      vec3 q = eye + ray * s;
      vec2 e = vec2(0.0035, -0.0035);
      vec3 n = normalize(e.xyy * drop(q + e.xyy) + e.yyx * drop(q + e.yyx) + e.yxy * drop(q + e.yxy) + e.xxx * drop(q + e.xxx));
      vec3 mirror = reflect(ray, n);
      float rim = pow(1.0 - max(dot(n, -ray), 0.0), 4.0);
      // What is hollow sees itself, and is darker.
      float open = clamp(0.35 + drop(q + n * 0.20) * 9.0, 0.35, 1.0);
      vec3 metal = around(mirror, 2.2) * mix(vec3(0.90), vec3(1.0), rim);
      metal = metal * open * (0.86 + 0.5 * rim);
      metal = mix(metal, metal * tone(u_first, 0.62) * 1.35, 0.20);
      light = metal;
    } else {
      // The edge is as smooth as a pixel allows.
      light *= 0.55 + 0.45 * smoothstep(0.0, 0.05, closest);
    }
  }
  show(light * 1.55);
}
