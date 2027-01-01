// A flight over mountains made of the music, towards a moon that is the cover. The nearest
// ridge is what sounds now, and the sound runs on over the ridges to the horizon.
float ground(float x, float id, float ago) {
  float side = abs(x);
  // The low notes stand at the sides, and high ones in the valley that leads to the moon.
  float pitch = clamp(0.80 - side * 0.235 + 0.05 * sin(id * 2.4 + x * 1.3), 0.03, 0.97);
  float loud = heard(pitch, ago);
  float rock = noise(vec2(x * 1.25 + id * 5.17, id * 1.7)) * 0.62 + noise(vec2(x * 3.7 - id * 3.1, id * 2.9)) * 0.27 + noise(vec2(x * 11.0, id * 7.7)) * 0.075;
  float walls = smoothstep(0.10, 2.3, side);
  return (0.05 + 0.95 * walls) * (0.22 + 0.5 * rock * 0.7 + 1.25 * loud * (0.35 + 0.85 * rock)) - 0.10;
}
void main() {
  float aspect = u_size.x / u_size.y;
  vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
  float far = -0.085;
  vec3 a = tone(u_first, 0.30), b = tone(u_second, 0.16), c = tone(u_third, 0.25);

  // The sky.
  float up = (p.y - far) / 0.6;
  vec3 deep = b * 0.055 + a * 0.012;
  vec3 light = mix(a * 0.34 + c * 0.05, deep, pow(clamp(up, 0.0, 1.0), 0.36));
  float veil = cloud(vec2(p.x * 1.1 + u_time * 0.012, p.y * 5.0 - u_time * 0.004));
  light += mix(a, c, veil) * 0.10 * smoothstep(0.48, 0.85, veil) * smoothstep(1.1, 0.1, up);
  vec2 cell = floor(p * 170.0);
  float star = hash(cell);
  light += vec3(0.5) * smoothstep(0.9965, 1.0, star) * smoothstep(0.25, 0.8, up) * (0.55 + 0.45 * sin(u_time * 1.4 + star * 900.0)) * smoothstep(0.62, 0.0, length(fract(p * 170.0) - 0.5)) * 1.3;

  // The moon, and its light in the air.
  vec2 m = p - vec2(0.0, 0.165);
  float r = 0.235 + 0.010 * u_beat;
  float d = length(m);
  vec3 mood = u_has > 0.5 ? mix(cover(vec2(0.5), 7.0) * 1.3, a, 0.55) : a;
  light += mood * (0.34 * exp(-max(d - r, 0.0) * 13.0) + 0.13 * exp(-max(d - r, 0.0) * 3.2)) * (0.6 + 0.9 * u_beat + 0.5 * u_full);
  float disc = smoothstep(1.5 / u_size.y, -1.5 / u_size.y, d - r);
  if (disc > 0.0) {
    vec2 st = vec2(m.x, -m.y) / (2.0 * r) * 0.96 + 0.5;
    vec3 art = u_has > 0.5 ? cover(st, 0.0) : mix(a, c, st.y) * 2.2;
    // A ball, lit from above, in the dust over the horizon.
    float edge = sqrt(max(1.0 - d * d / (r * r), 0.0));
    art = art * (0.62 + 0.45 * edge) + mood * 0.25 * (1.0 - edge);
    art = mix(art, a * 0.34 + c * 0.05, 0.6 * smoothstep(0.0, -0.24, m.y));
    light = mix(light, art, disc);
  }

  // The ridges, the nearest first.
  float run = u_time * 0.62;
  float part = fract(run), first = floor(run);
  float glow = 0.0;
  vec3 haze = a * 0.30 + c * 0.05;
  for (int i = 0; i < 34; i++) {
    float n = float(i) + 1.0 - part;
    float z = 0.52 + n * 0.25;
    float id = first + float(i);
    float x = p.x * z * 2.0;
    float ago = n * 0.052;
    float reach = 1.0 / z;
    float born = smoothstep(34.0, 28.0, n);
    float h = ground(x, id, ago);
    float y = far - 0.235 * reach + 0.27 * h * reach * born;
    if (p.y > y + 0.16 * reach) continue;
    float e = 0.004 * z;
    float slope = (ground(x + e, id, ago) - h) * 0.27 * reach * born / (e / (z * 2.0));
    float away = (p.y - y) / sqrt(1.0 + slope * slope);
    float fog = 1.0 - exp(-n * 0.085);
    float loud = smoothstep(0.05, 0.9, h);
    float fade = smoothstep(0.0, 1.0, n);
    vec3 rim = mix(mix(mix(c, a, 0.5 + 0.5 * sin(id * 0.9 + x * 0.6)), tone(u_second, 0.24), 0.5 + 0.5 * sin(x * 0.9 - id * 0.5)) * 1.1, vec3(0.8), 0.06 + 0.34 * loud * loud);
    float line = smoothstep(2.0, 0.6, abs(away) * u_size.y / max(1.15, 2.1 * reach));
    if (away < 0.0) {
      // The slope under the ridge: dark rock, with the moon's light on what faces it.
      float under = -away / reach;
      float facing = clamp(0.5 - slope * sign(p.x) * 0.55, 0.0, 1.0);
      float grain = noise(vec2(x * 16.0, (p.y - y) * z * 60.0 + id));
      vec3 rock = (b * 0.10 + a * 0.05) * (0.35 + 1.3 * facing) * (0.6 + 0.6 * grain) * exp(-under * 5.5);
      rock += rim * (0.10 + 0.75 * loud) * exp(-under * 30.0) * (0.45 + 0.55 * facing);
      rock = mix(rock, haze * (0.55 + 0.45 * u_beat * exp(-n * 0.1)), fog * 0.9);
      light = mix(light, rock + rim * line * (0.30 + 1.7 * loud) * (1.0 - fog * 0.55), fade);
      break;
    }
    light += fade * rim * (line * (0.30 + 1.7 * loud) + 0.10 * loud * exp(-away / reach * 42.0)) * (1.0 - fog * 0.55);
  }
  show(light * 1.5);
}
