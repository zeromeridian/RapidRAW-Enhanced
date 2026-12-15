// WebGL2 preview: draws a photo through the baked lattice with tetrahedral interpolation, as ThisIsRAW
// applies a .cube, then the steps ThisIsRAW runs after the LUT (`afterLut.glsl`). The lattice comes from the
// Rust core; this file only samples it. Adapted from Huebend's `ui/src/preview/renderer.ts`
// (`src-tauri/crates/lut_studio/SOURCE.md`): the photo is ThisIsRAW's 16-bit render as half floats, the
// canvas clears to transparent so the panel shows around the photo, and the photo is graded pixel by pixel
// at its own size first (the steps after the LUT read per-pixel planes), then drawn scaled.

import AFTER_LUT from './afterLut.glsl?raw';
import type { AfterLut, Lattice, Photo } from './api';

export type CompareMode = 'before' | 'split' | 'after';

const VERT = `#version 300 es
in vec2 aPos;
out vec2 vUv;
uniform vec4 uRect; // photo rect in clip space: x0, y0, x1, y1
void main() {
  vUv = vec2(aPos.x, 1.0 - aPos.y);
  vec2 p = mix(uRect.xy, uRect.zw, aPos);
  gl_Position = vec4(p, 0.0, 1.0);
}`;

/** Grades each photo pixel: through the look (or the "before" look), then the steps after the LUT. Fragment
 *  (x, y) is photo pixel (x, y), counted from the top row, as the target's rows follow the photo's. */
const GRADE = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler3D;
precision highp usampler2D;
precision highp sampler2DArray;
out vec4 outColor;
uniform sampler2D uPhoto;
uniform sampler3D uLut;
uniform int uSize;
// The "before" side: the photo itself (uBeforeSize 0) or another look, e.g. a base cube next to the sliders
// it was turned into.
uniform sampler3D uBefore;
uniform int uBeforeSize;
uniform int uMode;    // 0 before, 1 split, 2 after
uniform float uSplit; // split position in photo x, 0..1
uniform bool uAfterLut;
uniform float uGrainScale;
uniform usampler2D uBackdrop;
uniform usampler2D uSmoothing;
uniform bool uHasSmoothing;
uniform sampler2DArray uMasks;

ivec2 gPixel;
float mask_influence(uint i) {
  return texelFetch(uMasks, ivec3(gPixel, int(i)), 0).r;
}
vec3 blend_backdrop() {
  return vec3(texelFetch(uBackdrop, gPixel, 0).rgb) / 65535.0;
}
vec2 zone_smoothing_encoded() {
  return uHasSmoothing ? vec2(texelFetch(uSmoothing, gPixel, 0).rg) / 65535.0 : vec2(0.5);
}
#define AFTER_LUT_LAYOUT layout(std140)

${AFTER_LUT}

vec3 tetrahedral(sampler3D lut, int size, vec3 c) {
  #define at(i) texelFetch(lut, i, 0).rgb
  int uSize = size;
  float n = float(uSize - 1);
  vec3 p = clamp(c, 0.0, 1.0) * n;
  ivec3 i = min(ivec3(floor(p)), ivec3(uSize - 2));
  vec3 f = p - vec3(i);
  vec3 c000 = at(i);
  vec3 c111 = at(i + ivec3(1, 1, 1));
  if (f.r >= f.g) {
    if (f.g >= f.b) {
      return (1.0 - f.r) * c000 + (f.r - f.g) * at(i + ivec3(1, 0, 0)) + (f.g - f.b) * at(i + ivec3(1, 1, 0)) + f.b * c111;
    } else if (f.r >= f.b) {
      return (1.0 - f.r) * c000 + (f.r - f.b) * at(i + ivec3(1, 0, 0)) + (f.b - f.g) * at(i + ivec3(1, 0, 1)) + f.g * c111;
    } else {
      return (1.0 - f.b) * c000 + (f.b - f.r) * at(i + ivec3(0, 0, 1)) + (f.r - f.g) * at(i + ivec3(1, 0, 1)) + f.g * c111;
    }
  } else {
    if (f.b >= f.g) {
      return (1.0 - f.b) * c000 + (f.b - f.g) * at(i + ivec3(0, 0, 1)) + (f.g - f.r) * at(i + ivec3(0, 1, 1)) + f.r * c111;
    } else if (f.b >= f.r) {
      return (1.0 - f.g) * c000 + (f.g - f.b) * at(i + ivec3(0, 1, 0)) + (f.b - f.r) * at(i + ivec3(0, 1, 1)) + f.r * c111;
    } else {
      return (1.0 - f.g) * c000 + (f.g - f.r) * at(i + ivec3(0, 1, 0)) + (f.r - f.b) * at(i + ivec3(1, 1, 0)) + f.b * c111;
    }
  }
  #undef at
}

void main() {
  gPixel = ivec2(gl_FragCoord.xy);
  vec3 src = texelFetch(uPhoto, gPixel, 0).rgb;
  float x = (float(gPixel.x) + 0.5) / float(textureSize(uPhoto, 0).x);
  bool graded = uMode == 2 || (uMode == 1 && x >= uSplit);
  vec3 before = uBeforeSize > 0 ? tetrahedral(uBefore, uBeforeSize, src) : src;
  vec3 rgb = graded ? tetrahedral(uLut, uSize, src) : before;
  if (uAfterLut) rgb = after_lut(rgb, vec2(gPixel), uGrainScale);
  outColor = vec4(rgb, 1.0);
}`;

/** Draws the graded photo into its place on the canvas. */
const SHOW = `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;
uniform sampler2D uGraded;
void main() {
  outColor = vec4(texture(uGraded, vUv).rgb, 1.0);
}`;

/** Texture units. 2 is the accuracy check's target, as in Huebend. */
const UNIT = { photo: 0, lut: 1, target: 2, before: 3, backdrop: 4, smoothing: 5, masks: 6, graded: 7 };

const GRADE_UNIFORMS = [
  'uRect',
  'uPhoto',
  'uLut',
  'uSize',
  'uBefore',
  'uBeforeSize',
  'uMode',
  'uSplit',
  'uAfterLut',
  'uGrainScale',
  'uBackdrop',
  'uSmoothing',
  'uHasSmoothing',
  'uMasks',
] as const;

function compile(gl: WebGL2RenderingContext, type: number, src: string) {
  const s = gl.createShader(type)!;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? 'shader error');
  return s;
}

function link(gl: WebGL2RenderingContext, fragment: string) {
  const p = gl.createProgram()!;
  gl.attachShader(p, compile(gl, gl.VERTEX_SHADER, VERT));
  gl.attachShader(p, compile(gl, gl.FRAGMENT_SHADER, fragment));
  gl.bindAttribLocation(p, 0, 'aPos');
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? 'link error');
  return p;
}

/** Grain's scale for an image of this size: its shorter side over 1080, at least 0.1, as the shader's. */
const grainScale = (width: number, height: number) => Math.max(0.1, Math.min(width, height) / 1080);

export class PreviewRenderer {
  private gl: WebGL2RenderingContext;
  private grade: WebGLProgram;
  private show: WebGLProgram;
  private photoTex: WebGLTexture;
  private lutTex: WebGLTexture;
  private lutSize = 0;
  private beforeTex: WebGLTexture;
  private beforeSize = 0;
  private backdropTex: WebGLTexture;
  private smoothingTex: WebGLTexture;
  private masksTex: WebGLTexture;
  private settings: WebGLBuffer;
  private gradedTex: WebGLTexture;
  private gradedFb: WebGLFramebuffer;
  /** What the graded texture holds, so a redraw that changes none of it (a resize) only draws. */
  private graded: { mode: CompareMode; split: number; afterLut: boolean } | null = null;
  private photo: { width: number; height: number; afterLut: AfterLut | null } | null = null;
  private u: Record<(typeof GRADE_UNIFORMS)[number], WebGLUniformLocation | null>;
  private uShow: { rect: WebGLUniformLocation | null; graded: WebGLUniformLocation | null };
  /** Photo rect in canvas CSS pixels, for mapping the split handle. */
  rect = { x: 0, y: 0, w: 0, h: 0 };

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: false, preserveDrawingBuffer: false });
    if (!gl) throw new Error("WebGL2 is not available, so the preview can't be shown.");
    this.gl = gl;
    this.grade = link(gl, GRADE);
    this.show = link(gl, SHOW);
    const u = {} as Record<(typeof GRADE_UNIFORMS)[number], WebGLUniformLocation | null>;
    for (const name of GRADE_UNIFORMS) u[name] = gl.getUniformLocation(this.grade, name);
    this.u = u;
    this.uShow = {
      rect: gl.getUniformLocation(this.show, 'uRect'),
      graded: gl.getUniformLocation(this.show, 'uGraded'),
    };
    const block = gl.getUniformBlockIndex(this.grade, 'AfterLutBlock');
    gl.uniformBlockBinding(this.grade, block, 0);
    this.settings = gl.createBuffer()!;
    gl.bindBuffer(gl.UNIFORM_BUFFER, this.settings);
    gl.bufferData(
      gl.UNIFORM_BUFFER,
      gl.getActiveUniformBlockParameter(this.grade, block, gl.UNIFORM_BLOCK_DATA_SIZE) as number,
      gl.DYNAMIC_DRAW,
    );
    gl.bindBufferBase(gl.UNIFORM_BUFFER, 0, this.settings);

    const quad = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.photoTex = gl.createTexture()!;
    this.lutTex = gl.createTexture()!;
    this.beforeTex = gl.createTexture()!;
    this.backdropTex = gl.createTexture()!;
    this.smoothingTex = gl.createTexture()!;
    this.masksTex = gl.createTexture()!;
    this.gradedTex = gl.createTexture()!;
    this.gradedFb = gl.createFramebuffer()!;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    // Every sampler has a texture of its kind, even when the photo has no plane for it.
    this.setAfterLut(null, 1, 1);
  }

  /** Half floats round the 16-bit render by at most 1/4096 (0.25/1023), finer than a 10-bit display step. */
  setPhoto(photo: Photo) {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0 + UNIT.photo);
    gl.bindTexture(gl.TEXTURE_2D, this.photoTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, photo.width, photo.height, 0, gl.RGBA, gl.FLOAT, photo.pixels);
    nearest(gl, gl.TEXTURE_2D);
    this.setAfterLut(photo.afterLut, photo.width, photo.height);
    gl.activeTexture(gl.TEXTURE0 + UNIT.graded);
    gl.bindTexture(gl.TEXTURE_2D, this.gradedTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, photo.width, photo.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.photo = { width: photo.width, height: photo.height, afterLut: photo.afterLut };
    this.graded = null;
  }

  /** The planes and settings the steps after the LUT read; 1 × 1 placeholders when the photo has none. */
  private setAfterLut(afterLut: AfterLut | null, width: number, height: number) {
    const gl = this.gl;
    const plane = (
      unit: number,
      texture: WebGLTexture,
      internal: number,
      format: number,
      values: Uint16Array | null,
    ) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      const [w, h] = values ? [width, height] : [1, 1];
      gl.texImage2D(gl.TEXTURE_2D, 0, internal, w, h, 0, format, gl.UNSIGNED_SHORT, values);
      nearest(gl, gl.TEXTURE_2D);
    };
    plane(UNIT.backdrop, this.backdropTex, gl.RGB16UI, gl.RGB_INTEGER, afterLut?.backdrop ?? null);
    plane(UNIT.smoothing, this.smoothingTex, gl.RG16UI, gl.RG_INTEGER, afterLut?.smoothing ?? null);

    gl.activeTexture(gl.TEXTURE0 + UNIT.masks);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.masksTex);
    const masks = afterLut?.masks ?? [];
    const [w, h] = masks.length ? [width, height] : [1, 1];
    gl.texImage3D(gl.TEXTURE_2D_ARRAY, 0, gl.R8, w, h, Math.max(masks.length, 1), 0, gl.RED, gl.UNSIGNED_BYTE, null);
    masks.forEach((mask, layer) => {
      gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, layer, width, height, 1, gl.RED, gl.UNSIGNED_BYTE, mask);
    });
    nearest(gl, gl.TEXTURE_2D_ARRAY);

    if (afterLut) {
      gl.bindBuffer(gl.UNIFORM_BUFFER, this.settings);
      gl.bufferSubData(gl.UNIFORM_BUFFER, 0, afterLut.settings);
    }
  }

  setLattice(lattice: Lattice) {
    const gl = this.gl;
    const n = lattice.size;
    gl.activeTexture(gl.TEXTURE0 + UNIT.lut);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, n, n, n, 0, gl.RGB, gl.FLOAT, lattice.data);
    nearest(gl, gl.TEXTURE_3D);
    this.lutSize = n;
    this.graded = null;
  }

  /** The look for the "before" side of the split; `null` shows the photo itself there. */
  setBeforeLattice(lattice: Lattice | null) {
    const gl = this.gl;
    this.graded = null;
    if (!lattice) {
      this.beforeSize = 0;
      return;
    }
    const n = lattice.size;
    gl.activeTexture(gl.TEXTURE0 + UNIT.before);
    gl.bindTexture(gl.TEXTURE_3D, this.beforeTex);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, n, n, n, 0, gl.RGB, gl.FLOAT, lattice.data);
    nearest(gl, gl.TEXTURE_3D);
    this.beforeSize = n;
  }

  /** Runs the grading pass over a `width` × `height` target already bound as the framebuffer. */
  private runGrade(
    width: number,
    height: number,
    lutSize: number,
    mode: CompareMode,
    split: number,
    afterLut: boolean,
  ) {
    const gl = this.gl;
    gl.viewport(0, 0, width, height);
    gl.useProgram(this.grade);
    const u = this.u;
    gl.uniform4f(u.uRect, -1, -1, 1, 1);
    gl.uniform1i(u.uPhoto, UNIT.photo);
    gl.uniform1i(u.uLut, UNIT.lut);
    gl.uniform1i(u.uSize, lutSize);
    gl.uniform1i(u.uBefore, UNIT.before);
    gl.uniform1i(u.uBeforeSize, this.beforeSize);
    gl.uniform1i(u.uMode, mode === 'before' ? 0 : mode === 'split' ? 1 : 2);
    gl.uniform1f(u.uSplit, split);
    gl.uniform1i(u.uAfterLut, afterLut ? 1 : 0);
    gl.uniform1f(u.uGrainScale, grainScale(width, height));
    gl.uniform1i(u.uBackdrop, UNIT.backdrop);
    gl.uniform1i(u.uSmoothing, UNIT.smoothing);
    gl.uniform1i(u.uHasSmoothing, this.photo?.afterLut?.smoothing ? 1 : 0);
    gl.uniform1i(u.uMasks, UNIT.masks);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /** Runs `inputs` (8-bit RGBA, `width` × `height`, top row first) through the look alone with `lattice`,
   *  into a float buffer, so nothing is rounded to the display's 8 bits. Returns RGB per input, top row
   *  first. Used by Check Accuracy; the displayed photo and lattice are left as they were. */
  measure(inputs: Uint8Array, width: number, height: number, lattice: Lattice): Float32Array {
    const gl = this.gl;
    if (!gl.getExtension('EXT_color_buffer_float')) {
      throw new Error("this GPU can't render to a float buffer, so the check can't run");
    }
    const texture = (target: number) => {
      const t = gl.createTexture()!;
      gl.bindTexture(target, t);
      nearest(gl, target);
      return t;
    };
    gl.activeTexture(gl.TEXTURE0 + UNIT.photo);
    const src = texture(gl.TEXTURE_2D);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, inputs);
    gl.activeTexture(gl.TEXTURE0 + UNIT.lut);
    const lut = texture(gl.TEXTURE_3D);
    const n = lattice.size;
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, n, n, n, 0, gl.RGB, gl.FLOAT, lattice.data);
    gl.activeTexture(gl.TEXTURE0 + UNIT.target);
    const target = texture(gl.TEXTURE_2D);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, width, height, 0, gl.RGBA, gl.FLOAT, null);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target, 0);
    try {
      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
        throw new Error("the float buffer for the check couldn't be set up");
      }
      this.runGrade(width, height, n, 'after', 0, false);
      const rgba = new Float32Array(width * height * 4);
      gl.readPixels(0, 0, width, height, gl.RGBA, gl.FLOAT, rgba);
      // Row r of the target is input row r (the grading pass's rows follow its input's).
      const out = new Float32Array(width * height * 3);
      for (let i = 0; i < width * height; i++) {
        for (let k = 0; k < 3; k++) out[i * 3 + k] = rgba[i * 4 + k];
      }
      return out;
    } finally {
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.deleteFramebuffer(fb);
      for (const t of [src, lut, target]) gl.deleteTexture(t);
      // Put the preview's own textures back on their units.
      gl.activeTexture(gl.TEXTURE0 + UNIT.photo);
      gl.bindTexture(gl.TEXTURE_2D, this.photoTex);
      gl.activeTexture(gl.TEXTURE0 + UNIT.lut);
      gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    }
  }

  /** `afterLut` runs the steps after the LUT when the photo has any; off, the look shows alone (the area a
   *  layer or point applies to). */
  draw(mode: CompareMode, split: number, afterLut: boolean) {
    const { gl, canvas } = this;
    const dpr = window.devicePixelRatio || 1;
    const cw = canvas.clientWidth;
    const ch = canvas.clientHeight;
    if (canvas.width !== Math.round(cw * dpr) || canvas.height !== Math.round(ch * dpr)) {
      canvas.width = Math.round(cw * dpr);
      canvas.height = Math.round(ch * dpr);
    }
    const photo = this.photo;
    if (photo && this.lutSize) {
      const steps = afterLut && photo.afterLut !== null;
      const graded = this.graded;
      if (!graded || graded.mode !== mode || graded.split !== split || graded.afterLut !== steps) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.gradedFb);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.gradedTex, 0);
        this.runGrade(photo.width, photo.height, this.lutSize, mode, split, steps);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        this.graded = { mode, split, afterLut: steps };
      }
    }

    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (!photo || !this.lutSize) return;

    // Fit the photo inside the canvas.
    const scale = Math.min(cw / photo.width, ch / photo.height);
    const w = photo.width * scale;
    const h = photo.height * scale;
    const x = (cw - w) / 2;
    const y = (ch - h) / 2;
    this.rect = { x, y, w, h };
    const toClipX = (px: number) => (px / cw) * 2 - 1;
    const toClipY = (py: number) => 1 - (py / ch) * 2;

    gl.useProgram(this.show);
    gl.uniform4f(this.uShow.rect, toClipX(x), toClipY(y + h), toClipX(x + w), toClipY(y));
    gl.uniform1i(this.uShow.graded, UNIT.graded);
    gl.activeTexture(gl.TEXTURE0 + UNIT.graded);
    gl.bindTexture(gl.TEXTURE_2D, this.gradedTex);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }
}

function nearest(gl: WebGL2RenderingContext, target: number) {
  gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
}
