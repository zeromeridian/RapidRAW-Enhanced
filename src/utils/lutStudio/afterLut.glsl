// The steps ThisIsRAW's image shader runs after the LUT (`shader.wgsl`, `zone_tint.wgsl`,
// `blend_modes.wgsl`), ported line for line so LUT Studio's preview can run them after its live LUT:
// Black & White, Zone tints, grain and mask blend modes, in the shader's order. The preview
// (`renderer.ts`) and the parity test (`gpu_processing.rs`,
// `after_lut_glsl_matches_the_rendered_steps_after_the_lut`) include this file, so it is GLSL both
// ES 3.00 and 4.50 accept. Each host defines, before it, what a pixel reads that does not depend on
// the LUT:
//   float mask_influence(uint i)     the i-th listed mask's influence, 0–1
//   vec3 blend_backdrop()            the blend backdrop, 0–1 (`SampleProbe::BlendBackdrop`)
//   vec2 zone_smoothing_encoded()    the photo's and the profile's Zone smoothing factors as
//                                    `SampleProbe::ZoneSmoothing` stores them; 0.5 (a factor of 1)
//                                    when the photo has none
// and `AFTER_LUT_LAYOUT`, the layout qualifier of the settings' uniform block (its binding differs).
// The settings are `render.rs`'s `AfterLut`, whose std140 layout these structs match.

// `zone_tint::ZoneTintSettings`.
struct ZoneTint {
  vec4 zones[11];
  uint enabled;
  float protect;
  float luminance_weight_cap;
  uint has_luminance;
  vec4 luminance[3];
  vec4 smoothing;
};

struct AfterLutMask {
  vec4 grain;  // amount, size, roughness
  uvec4 steps; // Black & White (1 or 0), blend mode (0 is Normal)
};

struct AfterLut {
  ZoneTint profile_zone_tint;
  ZoneTint zone_tint;
  vec4 grain;
  uint monochrome;
  float profile_amount;
  uint mask_count;
  uint padding;
  AfterLutMask masks[32];
};

AFTER_LUT_LAYOUT uniform AfterLutBlock {
  AfterLut after_lut_settings;
};

// WGSL's `%` on floats truncates, unlike GLSL's `mod`.
float wgsl_mod(float x, float y) {
  return x - y * trunc(x / y);
}

float get_luma(vec3 c) {
  return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

vec3 srgb_to_linear(vec3 c) {
  vec3 higher = pow((c + vec3(0.055)) / (1.0 + 0.055), vec3(2.4));
  vec3 lower = c / 12.92;
  return mix(higher, lower, lessThanEqual(c, vec3(0.04045)));
}

vec3 linear_to_srgb(vec3 c) {
  vec3 c_clamped = clamp(c, vec3(0.0), vec3(1.0));
  vec3 higher = (1.0 + 0.055) * pow(c_clamped, vec3(1.0 / 2.4)) - vec3(0.055);
  vec3 lower = c_clamped * 12.92;
  return mix(higher, lower, lessThanEqual(c_clamped, vec3(0.0031308)));
}

vec3 monochrome_srgb(vec3 c) {
  return linear_to_srgb(vec3(get_luma(srgb_to_linear(max(c, vec3(0.0))))));
}

// Zone Tint (`zone_tint.wgsl`).

vec3 linear_srgb_to_oklab(vec3 c) {
  vec3 lms = vec3(
    0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b,
    0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b,
    0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b
  );
  vec3 root = sign(lms) * pow(abs(lms), vec3(1.0 / 3.0));
  return vec3(
    0.2104542553 * root.x + 0.7936177850 * root.y - 0.0040720468 * root.z,
    1.9779984951 * root.x - 2.4285922050 * root.y + 0.4505937099 * root.z,
    0.0259040371 * root.x + 0.7827717662 * root.y - 0.8086757660 * root.z
  );
}

vec3 oklab_to_linear_srgb(vec3 lab) {
  vec3 root = vec3(
    lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z,
    lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z,
    lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z
  );
  vec3 lms = root * root * root;
  return vec3(
    4.0767416621 * lms.x - 3.3077115913 * lms.y + 0.2309699292 * lms.z,
    -1.2684380046 * lms.x + 2.6097574011 * lms.y - 0.3413193965 * lms.z,
    -0.0041960863 * lms.x - 0.7034186147 * lms.y + 1.7076147010 * lms.z
  );
}

bool in_unit_gamut(vec3 c) {
  return all(greaterThanEqual(c, vec3(0.0))) && all(lessThanEqual(c, vec3(1.0)));
}

vec3 zone_tint_oklab(vec3 srgb) {
  return linear_srgb_to_oklab(srgb_to_linear(clamp(srgb, vec3(0.0), vec3(1.0))));
}

float zone_tint_weight_lightness(float l, float smoothing_factor) {
  return clamp(l * smoothing_factor, max(l - 0.1, 0.0), min(l + 0.1, 1.0));
}

vec3 apply_zone_tint(vec3 srgb, ZoneTint tint, float smoothing_factor) {
  vec3 lab = zone_tint_oklab(srgb);
  float l = lab.x;
  float weight_l = zone_tint_weight_lightness(l, smoothing_factor);

  float nearest = 1e30;
  for (int n = 0; n < 11; n++) {
    float d = weight_l - tint.zones[n].z;
    nearest = min(nearest, d * d * tint.zones[n].w);
  }
  float weight_sum = 0.0;
  vec2 chroma = vec2(0.0);
  for (int n = 0; n < 11; n++) {
    vec4 zone = tint.zones[n];
    float d = weight_l - zone.z;
    float weight = exp(nearest - d * d * zone.w);
    weight_sum += weight;
    chroma += weight * zone.xy;
  }
  float protection = 1.0;
  if (tint.protect > 0.0) {
    protection = smoothstep(0.0, tint.protect, l) * (1.0 - smoothstep(1.0 - tint.protect, 1.0, l));
  }
  chroma *= protection / weight_sum;

  float new_l = l;
  if (tint.has_luminance == 1u) {
    float nearest_l = 1e30;
    for (int n = 0; n < 11; n++) {
      float d = l - tint.zones[n].z;
      nearest_l = min(nearest_l, d * d * min(tint.zones[n].w, tint.luminance_weight_cap));
    }
    float luminance_weight_sum = 0.0;
    float shift = 0.0;
    for (int n = 0; n < 11; n++) {
      float d = l - tint.zones[n].z;
      float weight = exp(nearest_l - d * d * min(tint.zones[n].w, tint.luminance_weight_cap));
      luminance_weight_sum += weight;
      shift += weight * tint.luminance[n / 4][n % 4];
    }
    new_l = clamp(l + shift / luminance_weight_sum, 0.0, 1.0);
  }
  if (chroma.x == 0.0 && chroma.y == 0.0 && new_l == l) {
    return srgb;
  }

  vec3 full = oklab_to_linear_srgb(vec3(new_l, lab.yz + chroma));
  if (in_unit_gamut(full)) {
    return linear_to_srgb(full);
  }
  vec2 kept = lab.yz;
  vec2 added = chroma;
  if (!in_unit_gamut(oklab_to_linear_srgb(vec3(new_l, lab.yz)))) {
    kept = vec2(0.0);
    added = lab.yz + chroma;
  }
  float inside = 0.0;
  float outside = 1.0;
  for (int i = 0; i < 12; i++) {
    float share = 0.5 * (inside + outside);
    if (in_unit_gamut(oklab_to_linear_srgb(vec3(new_l, kept + added * share)))) {
      inside = share;
    } else {
      outside = share;
    }
  }
  return linear_to_srgb(oklab_to_linear_srgb(vec3(new_l, kept + added * inside)));
}

// The custom profile's Zone Editor, blended by its Amount, then the photo's own.
vec3 apply_zone_tints(vec3 srgb) {
  // The probe stores each factor f as f / (1 + f).
  vec2 encoded = zone_smoothing_encoded();
  vec2 smoothing = encoded / max(1.0 - encoded, 1e-6);
  vec3 toned = srgb;
  if (after_lut_settings.profile_zone_tint.enabled == 1u) {
    vec3 profile_toned = apply_zone_tint(toned, after_lut_settings.profile_zone_tint, smoothing.y);
    toned = clamp(toned + after_lut_settings.profile_amount * (profile_toned - toned), vec3(0.0), vec3(1.0));
  }
  if (after_lut_settings.zone_tint.enabled == 1u) {
    toned = apply_zone_tint(toned, after_lut_settings.zone_tint, smoothing.x);
  }
  return toned;
}

// Grain (`shader.wgsl`).

float grain_hash(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

float gradient_noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);

  vec2 ga = vec2(grain_hash(i + vec2(0.0, 0.0)), grain_hash(i + vec2(0.0, 0.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
  vec2 gb = vec2(grain_hash(i + vec2(1.0, 0.0)), grain_hash(i + vec2(1.0, 0.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
  vec2 gc = vec2(grain_hash(i + vec2(0.0, 1.0)), grain_hash(i + vec2(0.0, 1.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
  vec2 gd = vec2(grain_hash(i + vec2(1.0, 1.0)), grain_hash(i + vec2(1.0, 1.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;

  float dot_00 = dot(ga, f - vec2(0.0, 0.0));
  float dot_10 = dot(gb, f - vec2(1.0, 0.0));
  float dot_01 = dot(gc, f - vec2(0.0, 1.0));
  float dot_11 = dot(gd, f - vec2(1.0, 1.0));

  float bottom_interp = mix(dot_00, dot_10, u.x);
  float top_interp = mix(dot_01, dot_11, u.x);
  return mix(bottom_interp, top_interp, u.y);
}

// `grain` is amount, size and roughness; `scale` the image's shorter side over 1080 (at least 0.1).
vec3 grain_delta(vec3 color_in, vec2 coord, vec4 grain, float scale) {
  if (grain.x <= 0.0) {
    return vec3(0.0);
  }
  float grain_frequency = (1.0 / max(grain.y, 0.1)) / scale;
  float luma = max(0.0, get_luma(color_in));
  float luma_mask = smoothstep(0.0, 0.15, luma) * (1.0 - smoothstep(0.6, 1.0, luma));
  vec2 base_coord = coord * grain_frequency;
  vec2 rough_coord = coord * grain_frequency * 0.6;
  float noise_base = gradient_noise(base_coord);
  float noise_rough = gradient_noise(rough_coord + vec2(5.2, 1.3));
  float noise_val = mix(noise_base, noise_rough, grain.z);
  return vec3(noise_val) * grain.x * 0.5 * luma_mask;
}

// Mask blend modes (`blend_modes.wgsl`).

vec3 rgb_to_hsl(vec3 c) {
  float maximum = max(c.r, max(c.g, c.b));
  float minimum = min(c.r, min(c.g, c.b));
  float delta = maximum - minimum;
  float lightness = (maximum + minimum) * 0.5;
  float hue = 0.0;
  float saturation = 0.0;
  if (delta > 0.000001) {
    saturation = delta / max(0.000001, 1.0 - abs(2.0 * lightness - 1.0));
    if (maximum == c.r) { hue = 60.0 * wgsl_mod((c.g - c.b) / delta, 6.0); }
    else if (maximum == c.g) { hue = 60.0 * (((c.b - c.r) / delta) + 2.0); }
    else { hue = 60.0 * (((c.r - c.g) / delta) + 4.0); }
    if (hue < 0.0) { hue += 360.0; }
  }
  return vec3(hue, saturation, lightness);
}

vec3 hsl_to_rgb(vec3 c) {
  float chroma = (1.0 - abs(2.0 * c.z - 1.0)) * c.y;
  float x = chroma * (1.0 - abs(wgsl_mod(c.x / 60.0, 2.0) - 1.0));
  float offset = c.z - chroma * 0.5;
  vec3 rgb = vec3(0.0);
  if (c.x < 60.0) { rgb = vec3(chroma, x, 0.0); }
  else if (c.x < 120.0) { rgb = vec3(x, chroma, 0.0); }
  else if (c.x < 180.0) { rgb = vec3(0.0, chroma, x); }
  else if (c.x < 240.0) { rgb = vec3(0.0, x, chroma); }
  else if (c.x < 300.0) { rgb = vec3(x, 0.0, chroma); }
  else { rgb = vec3(chroma, 0.0, x); }
  return rgb + vec3(offset);
}

float color_burn_channel(float backdrop, float source) {
  if (source <= 0.0) { return 0.0; }
  return 1.0 - min(1.0, (1.0 - backdrop) / source);
}

float color_dodge_channel(float backdrop, float source) {
  if (source >= 1.0) { return 1.0; }
  return min(1.0, backdrop / (1.0 - source));
}

float soft_light_channel(float backdrop, float source) {
  if (source <= 0.5) {
    return backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop);
  }
  float d;
  if (backdrop <= 0.25) { d = ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop; }
  else { d = sqrt(backdrop); }
  return backdrop + (2.0 * source - 1.0) * (d - backdrop);
}

float vivid_light_channel(float backdrop, float source) {
  if (source < 0.5) { return color_burn_channel(backdrop, 2.0 * source); }
  return color_dodge_channel(backdrop, 2.0 * (source - 0.5));
}

float overlay_channel(float a, float b, bool upper) {
  return upper ? 1.0 - 2.0 * (1.0 - a) * (1.0 - b) : 2.0 * a * b;
}

float pin_light_channel(float backdrop, float source) {
  return source > 0.5 ? max(backdrop, 2.0 * source - 1.0) : min(backdrop, 2.0 * source);
}

vec3 blend_colors(vec3 backdrop_input, vec3 source_input, uint mode) {
  vec3 backdrop = clamp(backdrop_input, vec3(0.0), vec3(1.0));
  vec3 source = clamp(source_input, vec3(0.0), vec3(1.0));
  if (mode == 1u) { return min(backdrop, source); }
  if (mode == 2u) { return backdrop * source; }
  if (mode == 3u) { return vec3(color_burn_channel(backdrop.r, source.r), color_burn_channel(backdrop.g, source.g), color_burn_channel(backdrop.b, source.b)); }
  if (mode == 4u) { return max(vec3(0.0), backdrop + source - 1.0); }
  if (mode == 5u) { return max(backdrop, source); }
  if (mode == 6u) { return backdrop + source - backdrop * source; }
  if (mode == 7u) { return vec3(color_dodge_channel(backdrop.r, source.r), color_dodge_channel(backdrop.g, source.g), color_dodge_channel(backdrop.b, source.b)); }
  if (mode == 8u) { return min(vec3(1.0), backdrop + source); }
  if (mode == 9u) {
    return vec3(overlay_channel(backdrop.r, source.r, backdrop.r > 0.5), overlay_channel(backdrop.g, source.g, backdrop.g > 0.5), overlay_channel(backdrop.b, source.b, backdrop.b > 0.5));
  }
  if (mode == 10u) { return vec3(soft_light_channel(backdrop.r, source.r), soft_light_channel(backdrop.g, source.g), soft_light_channel(backdrop.b, source.b)); }
  if (mode == 11u) {
    return vec3(overlay_channel(backdrop.r, source.r, source.r > 0.5), overlay_channel(backdrop.g, source.g, source.g > 0.5), overlay_channel(backdrop.b, source.b, source.b > 0.5));
  }
  vec3 vivid = vec3(vivid_light_channel(backdrop.r, source.r), vivid_light_channel(backdrop.g, source.g), vivid_light_channel(backdrop.b, source.b));
  if (mode == 12u) { return vivid; }
  if (mode == 13u) { return clamp(backdrop + 2.0 * source - 1.0, vec3(0.0), vec3(1.0)); }
  if (mode == 14u) { return vec3(pin_light_channel(backdrop.r, source.r), pin_light_channel(backdrop.g, source.g), pin_light_channel(backdrop.b, source.b)); }
  if (mode == 15u) { return vec3(greaterThanEqual(vivid, vec3(0.5))); }
  vec3 backdrop_hsl = rgb_to_hsl(backdrop);
  vec3 source_hsl = rgb_to_hsl(source);
  if (mode == 16u) { return hsl_to_rgb(vec3(source_hsl.x, backdrop_hsl.y, backdrop_hsl.z)); }
  if (mode == 17u) { return hsl_to_rgb(vec3(backdrop_hsl.x, source_hsl.y, backdrop_hsl.z)); }
  if (mode == 18u) { return hsl_to_rgb(vec3(source_hsl.x, source_hsl.y, backdrop_hsl.z)); }
  if (mode == 19u) { return hsl_to_rgb(vec3(backdrop_hsl.x, backdrop_hsl.y, source_hsl.z)); }
  return source;
}

// The steps after the LUT on `rgb`, the photo through the LUT, at pixel `coord` (top left 0, 0) of
// an image whose grain `scale` is its shorter side over 1080 (at least 0.1).
vec3 after_lut(vec3 rgb, vec2 coord, float scale) {
  uint mask_count = after_lut_settings.mask_count;
  if (after_lut_settings.monochrome == 1u) {
    rgb = monochrome_srgb(rgb);
  }
  for (uint i = 0u; i < mask_count; i++) {
    float influence = mask_influence(i);
    if (influence > 0.001 && after_lut_settings.masks[i].steps.x == 1u) {
      rgb = mix(rgb, monochrome_srgb(rgb), influence);
    }
  }
  rgb = apply_zone_tints(rgb);

  rgb += grain_delta(rgb, coord, after_lut_settings.grain, scale);
  for (uint i = 0u; i < mask_count; i++) {
    float influence = mask_influence(i);
    if (influence > 0.001) {
      rgb += grain_delta(rgb, coord, after_lut_settings.masks[i].grain, scale) * influence;
    }
  }

  for (uint i = 0u; i < mask_count; i++) {
    uint mode = after_lut_settings.masks[i].steps.y;
    if (mode != 0u) {
      float influence = mask_influence(i);
      if (influence > 0.001) {
        rgb = mix(rgb, blend_colors(blend_backdrop(), rgb, mode), influence);
      }
    }
  }
  return rgb;
}
