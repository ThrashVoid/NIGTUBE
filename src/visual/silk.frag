// Sheets of silk, each woven from threads, hanging in the dark. Every sheet belongs to some of
// the pitches, and what sounds runs from the middle out along it.
void main() {
  float aspect = u_size.x / u_size.y;
  vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
  float t = u_time * 0.34;
  vec3 a = tone(u_first, 0.24), b = tone(u_second, 0.20), c = tone(u_third, 0.20);
  vec3 light = (b * 0.05 + a * 0.02) * exp(-dot(p * vec2(0.8, 1.5), p * vec2(0.8, 1.5)) * 2.0);
  float side = sqrt(p.x * p.x + 0.012);
  for (int i = 0; i < 6; i++) {
    float f = float(i);
    float pitch = 0.07 + 0.145 * f;
    float ago = side * 0.85;
    // Wide enough that a single loud pitch is a fold and not a crease.
    float loud = heard(pitch, ago) * 0.26 + (heard(pitch + 0.025, ago) + heard(pitch - 0.025, ago)) * 0.19 + (heard(pitch + 0.05, ago + 0.03) + heard(pitch - 0.05, ago - 0.03)) * 0.11 + heard(pitch, ago + 0.06) * 0.14;
    float tail = smoothstep(aspect * 0.60, aspect * 0.18, side);
    float s = p.x * (1.15 + 0.16 * f) + f * 1.9;
    // Where its middle hangs, and how far it is turned towards the eye.
    float y = 0.19 * sin(s * 1.25 + t * (0.9 + 0.13 * f)) + 0.085 * sin(s * 2.7 - t * 1.4 + f) + 0.05 * (f - 2.5) * 0.9;
    y += (0.105 * loud) * sin(s * (7.0 + f) - t * 7.0) * tail;
    float turn = sin(s * 1.9 - t * (1.1 - 0.1 * f) + f * 2.3);
    float wide = (0.060 + 0.25 * loud * tail) * (0.30 + 0.70 * abs(turn)) + 0.010;
    float v = (p.y - y) / wide;
    float over = abs(v);
    vec3 dye = mix(mix(a, b, 0.5 + 0.5 * sin(s * 0.9 + f * 1.3)), c, 0.5 + 0.5 * sin(v * 1.2 + s * 1.3 + t));
    // Light that the sheet throws around itself.
    light += dye * (0.05 + 0.34 * loud) * exp(-max(over - 1.0, 0.0) * wide * 15.0) * 0.55 * (0.4 + 0.6 * tail);
    if (over < 1.04) {
      float count = 30.0;
      // The threads lie closer where the cloth curves away.
      float w = asin(clamp(v, -1.0, 1.0)) / 1.5708;
      float at = w * count + 2.4 * sin(s * 1.6 + f) + loud * 2.0;
      float pixel = count / (wide * u_size.y) / max(sqrt(1.0 - min(v * v, 0.98)), 0.15) * 0.64;
      float near = abs(fract(at) - 0.5);
      float thread = smoothstep(0.5, 0.5 - max(pixel * 1.3, 0.30), 0.5 - near) ;
      thread = mix(thread, 0.45, smoothstep(0.35, 1.1, pixel));
      float own = 0.55 + 0.9 * hash(vec2(floor(at), f));
      float shine = pow(max(0.0, 1.0 - abs(w - 0.45 * sin(s * 3.1 + t * 1.7))), 7.0);
      float fold = 1.0 / (0.42 + 1.5 * abs(turn));
      float body = (0.07 + 0.55 * thread * own) * fold * (0.26 + 1.5 * loud) + shine * (0.16 + 0.95 * loud) * (0.25 + 0.75 * thread);
      float hem = smoothstep(1.04, 0.94, over) ;
      hem *= 1.0 + 1.6 * exp(-abs(over - 0.97) * 46.0);
      light = light * (1.0 - 0.40 * hem) + mix(dye, vec3(0.75), shine * 0.30) * body * hem * (0.30 + 0.70 * tail);
    }
  }
  // Dust that is lit by it.
  vec2 q = p * 46.0 + vec2(u_time * 0.35, sin(u_time * 0.2) * 0.8);
  float mote = hash(floor(q));
  light += mix(a, vec3(0.6), 0.5) * smoothstep(0.985, 1.0, mote) * exp(-dot(fract(q) - 0.5, fract(q) - 0.5) * 50.0) * (0.25 + 1.6 * u_high);
  light *= 1.0 + 0.30 * u_beat;
  show(light * 1.75);
}
