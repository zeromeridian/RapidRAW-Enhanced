// The output store and 16-bit output, part of the image shader
// (`gpu_processing::image_shader_source`).

override HIGH_PRECISION_OUTPUT: u32 = 0u;

// A colour as 16-bit codes, for the `rgba16uint` output of 16-bit renders
// (`gpu_processing::high_precision_shader_source`). NaN is tested on its bits,
// since a compiler may fold `x != x` away, and becomes 0, the code it got before.
fn encode_unorm16(color: vec4<f32>) -> vec4<u32> {
    let is_nan = (bitcast<vec4<u32>>(color) & vec4<u32>(0x7fffffffu)) > vec4<u32>(0x7f800000u);
    let finite = select(color, vec4<f32>(0.0), is_nan);
    return vec4<u32>(round(clamp(finite, vec4<f32>(0.0), vec4<f32>(1.0)) * 65535.0));
}

// Every write to `output_texture` goes through here, so the 16-bit variant
// can swap this one store for integer codes.
fn store_output(coords: vec2<u32>, color: vec4<f32>) {
    textureStore(output_texture, coords, color);
}
