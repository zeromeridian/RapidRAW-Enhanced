// WebGL2 preview: draws a photo through the baked lattice with tetrahedral interpolation, as ThisIsRAW
// applies a .cube. The lattice comes from the Rust core; this file only samples it. Adapted from Huebend's
// `ui/src/preview/renderer.ts` (`src-tauri/crates/lut_studio/SOURCE.md`): the photo is ThisIsRAW's 16-bit
// render as half floats, and the canvas clears to transparent so the panel shows around the photo.

import type { Lattice, Photo } from './api';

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

const FRAG = `#version 300 es
precision highp float;
precision highp sampler3D;
in vec2 vUv;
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
  vec3 src = texture(uPhoto, vUv).rgb;
  bool graded = uMode == 2 || (uMode == 1 && vUv.x >= uSplit);
  vec3 before = uBeforeSize > 0 ? tetrahedral(uBefore, uBeforeSize, src) : src;
  outColor = vec4(graded ? tetrahedral(uLut, uSize, src) : before, 1.0);
}`;

function compile(gl: WebGL2RenderingContext, type: number, src: string) {
  const s = gl.createShader(type)!;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? 'shader error');
  return s;
}

export class PreviewRenderer {
  private gl: WebGL2RenderingContext;
  private program: WebGLProgram;
  private photoTex: WebGLTexture;
  private lutTex: WebGLTexture;
  private lutSize = 0;
  private beforeTex: WebGLTexture;
  private beforeSize = 0;
  private photo: { width: number; height: number } | null = null;
  private u: Record<string, WebGLUniformLocation | null> = {};
  /** Photo rect in canvas CSS pixels, for mapping the split handle. */
  rect = { x: 0, y: 0, w: 0, h: 0 };

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: false, preserveDrawingBuffer: false });
    if (!gl) throw new Error("WebGL2 is not available, so the preview can't be shown.");
    this.gl = gl;
    const p = gl.createProgram()!;
    gl.attachShader(p, compile(gl, gl.VERTEX_SHADER, VERT));
    gl.attachShader(p, compile(gl, gl.FRAGMENT_SHADER, FRAG));
    gl.bindAttribLocation(p, 0, 'aPos');
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? 'link error');
    this.program = p;
    for (const name of ['uRect', 'uPhoto', 'uLut', 'uSize', 'uBefore', 'uBeforeSize', 'uMode', 'uSplit']) {
      this.u[name] = gl.getUniformLocation(p, name);
    }
    const quad = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.photoTex = gl.createTexture()!;
    this.lutTex = gl.createTexture()!;
    this.beforeTex = gl.createTexture()!;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  }

  /** Half floats round the 16-bit render by at most 1/4096 (0.25/1023), finer than a 10-bit display step. */
  setPhoto(photo: Photo) {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.photoTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, photo.width, photo.height, 0, gl.RGBA, gl.FLOAT, photo.pixels);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.photo = { width: photo.width, height: photo.height };
  }

  setLattice(lattice: Lattice) {
    const gl = this.gl;
    const n = lattice.size;
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, n, n, n, 0, gl.RGB, gl.FLOAT, lattice.data);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    this.lutSize = n;
  }

  /** The look for the "before" side of the split; `null` shows the photo itself there. Texture unit 3, as in
   *  Huebend, where unit 2 is the accuracy check's target. */
  setBeforeLattice(lattice: Lattice | null) {
    const gl = this.gl;
    if (!lattice) {
      this.beforeSize = 0;
      return;
    }
    const n = lattice.size;
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_3D, this.beforeTex);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, n, n, n, 0, gl.RGB, gl.FLOAT, lattice.data);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_3D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    this.beforeSize = n;
  }

  /** Runs `inputs` (8-bit RGBA, `width` × `height`, top row first) through the preview shader with
   *  `lattice`, into a float buffer, so nothing is rounded to the display's 8 bits. Returns RGB per input,
   *  top row first. Used by Check Accuracy; the displayed photo and lattice are left as they were. */
  measure(inputs: Uint8Array, width: number, height: number, lattice: Lattice): Float32Array {
    const gl = this.gl;
    if (!gl.getExtension('EXT_color_buffer_float')) {
      throw new Error("this GPU can't render to a float buffer, so the check can't run");
    }
    const texture = (target: number) => {
      const t = gl.createTexture()!;
      gl.bindTexture(target, t);
      gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      return t;
    };
    gl.activeTexture(gl.TEXTURE0);
    const src = texture(gl.TEXTURE_2D);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, inputs);
    gl.activeTexture(gl.TEXTURE1);
    const lut = texture(gl.TEXTURE_3D);
    const n = lattice.size;
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, n, n, n, 0, gl.RGB, gl.FLOAT, lattice.data);
    gl.activeTexture(gl.TEXTURE2);
    const target = texture(gl.TEXTURE_2D);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, width, height, 0, gl.RGBA, gl.FLOAT, null);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target, 0);
    try {
      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
        throw new Error("the float buffer for the check couldn't be set up");
      }
      gl.viewport(0, 0, width, height);
      gl.useProgram(this.program);
      gl.uniform4f(this.u.uRect, -1, -1, 1, 1);
      gl.uniform1i(this.u.uPhoto, 0);
      gl.uniform1i(this.u.uLut, 1);
      gl.uniform1i(this.u.uSize, n);
      gl.uniform1i(this.u.uBefore, 3);
      gl.uniform1i(this.u.uBeforeSize, 0);
      gl.uniform1i(this.u.uMode, 2);
      gl.uniform1f(this.u.uSplit, 0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      const rgba = new Float32Array(width * height * 4);
      gl.readPixels(0, 0, width, height, gl.RGBA, gl.FLOAT, rgba);
      // readPixels starts at the bottom row, where the vertex shader puts the input's last row
      // (vUv.y = 1 - aPos.y): result row r is input row height-1-r.
      const out = new Float32Array(width * height * 3);
      for (let y = 0; y < height; y++) {
        const from = (height - 1 - y) * width;
        for (let x = 0; x < width; x++) {
          for (let k = 0; k < 3; k++) out[(y * width + x) * 3 + k] = rgba[(from + x) * 4 + k];
        }
      }
      return out;
    } finally {
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.deleteFramebuffer(fb);
      for (const t of [src, lut, target]) gl.deleteTexture(t);
      // Put the preview's own textures back on their units.
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.photoTex);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    }
  }

  draw(mode: CompareMode, split: number) {
    const { gl, canvas } = this;
    const dpr = window.devicePixelRatio || 1;
    const cw = canvas.clientWidth;
    const ch = canvas.clientHeight;
    if (canvas.width !== Math.round(cw * dpr) || canvas.height !== Math.round(ch * dpr)) {
      canvas.width = Math.round(cw * dpr);
      canvas.height = Math.round(ch * dpr);
    }
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (!this.photo || !this.lutSize) return;

    // Fit the photo inside the canvas.
    const scale = Math.min(cw / this.photo.width, ch / this.photo.height);
    const w = this.photo.width * scale;
    const h = this.photo.height * scale;
    const x = (cw - w) / 2;
    const y = (ch - h) / 2;
    this.rect = { x, y, w, h };
    const toClipX = (px: number) => (px / cw) * 2 - 1;
    const toClipY = (py: number) => 1 - (py / ch) * 2;

    gl.useProgram(this.program);
    gl.uniform4f(this.u.uRect, toClipX(x), toClipY(y + h), toClipX(x + w), toClipY(y));
    gl.uniform1i(this.u.uPhoto, 0);
    gl.uniform1i(this.u.uLut, 1);
    gl.uniform1i(this.u.uSize, this.lutSize);
    gl.uniform1i(this.u.uBefore, 3);
    gl.uniform1i(this.u.uBeforeSize, this.beforeSize);
    gl.uniform1i(this.u.uMode, mode === 'before' ? 0 : mode === 'split' ? 1 : 2);
    gl.uniform1f(this.u.uSplit, split);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.photoTex);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_3D, this.beforeTex);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }
}
