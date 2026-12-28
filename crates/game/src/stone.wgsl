// Procedural stone and aged metal, evaluated in each part's own space.
#import bevy_pbr::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
}
#ifdef PREPASS_PIPELINE
#import bevy_pbr::{
    prepass_io::{VertexOutput, FragmentOutput},
    pbr_deferred_functions::deferred_output,
}
#else
#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}
#endif

struct Stone {
    base: vec4<f32>,
    vein: vec4<f32>,
    trim_color: vec4<f32>,
    glow: vec4<f32>,
    // scale, roughness, vein amount, bump strength
    params: vec4<f32>,
    // ember level, crack glow, wetness, 1 for broken pieces
    state: vec4<f32>,
    // 1 for plate armour, 1 to imitate reflections where none can be computed, metalness
    skin: vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> stone: Stone;

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), u.x);
    let b = mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), u.x);
    let c = mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), u.x);
    let d = mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}
// Octaves fade out before they get smaller than a pixel, which prevents shimmer.
fn fbm(p0: vec3<f32>, octaves: i32, footprint: f32) -> f32 {
    var p = p0;
    var amp = 0.5;
    var sum = 0.0;
    var size = footprint;
    for (var i = 0; i < octaves; i++) {
        let keep = 1.0 - smoothstep(0.35, 0.9, size);
        sum += amp * mix(0.5, noise(p), keep);
        if keep <= 0.0 { sum += amp * 0.5; break; }
        p = p * 2.03 + vec3(17.1, 9.2, 5.7);
        amp *= 0.5;
        size *= 2.03;
    }
    return sum;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let seed = in.uv_b.y;
    let local = vec3(in.uv, in.uv_b.x);
    let p = local * stone.params.x + vec3(seed * 3.7, seed * 1.3, seed * 5.1);
    let foot = max(length(dpdx(p)), length(dpdy(p)));

    let ao = in.color.r;
    let wear = min(in.color.g, 1.0);
    let bare = smoothstep(1.2, 1.8, in.color.g);
    let plate = stone.skin.x;
    let metal = smoothstep(0.4, 0.6, in.color.b);
    let ember = smoothstep(0.4, 0.6, in.color.a);

    // Marble: thin ridges in a warped field, plus broad tonal drift.
    let warp = vec3(fbm(p * 1.7, 3, foot * 1.7), fbm(p * 1.7 + 31.0, 3, foot * 1.7), fbm(p * 1.7 + 57.0, 3, foot * 1.7));
    let field = fbm(p * 2.3 + warp * 3.2, 5, foot * 2.3);
    let ridge = 1.0 - abs(field * 2.0 - 0.96) ;
    let vein = pow(clamp(ridge, 0.0, 1.0), 22.0) * stone.params.z;
    let drift = fbm(p * 0.9 + warp, 3, foot);
    let grain = fbm(p * 34.0, 3, foot * 34.0);
    let pits = smoothstep(0.62, 0.8, fbm(p * 13.0 + 7.0, 3, foot * 13.0));

    var color = stone.base.rgb * (0.62 + 0.75 * drift) * (0.86 + 0.28 * grain);
    color = mix(color, stone.vein.rgb, clamp(vein, 0.0, 0.85));
    color *= 1.0 - 0.45 * pits;
    // Grime settles in hollows; raised edges are rubbed pale.
    let grime = smoothstep(0.75, 0.25, ao + grain * 0.2 - 0.1);
    color = mix(color, color * vec3(0.32, 0.28, 0.24), grime);
    color = mix(color, color * 1.35 + 0.02, wear * 0.35 * (1.0 - grime));
    var rough = clamp(stone.params.y + (grain - 0.45) * 0.3 + pits * 0.3 + grime * 0.25 - vein * 0.1, 0.06, 1.0);

    if plate > 0.5 {
        // Steel: brushed grain, fine scratches, tarnish that gathers in the seams.
        let brush = noise(vec3(p.x * 7.0, p.y * 95.0, p.z * 7.0)) * (1.0 - smoothstep(0.3, 0.9, foot * 95.0));
        let line = abs(noise(vec3(p.x * 9.0 + p.y * 14.0, p.y * 3.0, p.z * 9.0)) * 2.0 - 1.0);
        let scratch = (1.0 - smoothstep(0.0, 0.05, line)) * smoothstep(0.5, 0.7, drift);
        let tarnish = smoothstep(0.5, 0.75, drift) * 0.35 + grime * 0.8;
        color = stone.base.rgb * (0.88 + 0.2 * brush);
        color = mix(color, color * vec3(0.42, 0.36, 0.3), clamp(tarnish, 0.0, 1.0));
        color = mix(color, color * 1.4 + 0.05, wear * 0.45 + scratch * 0.35);
        color = mix(color, vec3(0.82, 0.8, 0.77) * (0.7 + 0.5 * brush), bare * 0.85);
        rough = clamp(stone.params.y + tarnish * 0.3 + brush * 0.12 + scratch * 0.15 + bare * 0.12, 0.12, 0.8);
    }

    // Bronze: bright on edges, tarnished in recesses.
    let patina = smoothstep(0.45, 0.95, drift * 0.8 + (1.0 - ao) * 0.7 + pits * 0.2 - wear * 0.25);
    let bronze = mix(stone.trim_color.rgb * (0.8 + 0.4 * grain), stone.trim_color.rgb * vec3(0.22, 0.3, 0.27), patina);
    color = mix(color, bronze, metal);
    rough = mix(rough, clamp(0.24 + 0.35 * patina + 0.2 * (grain - 0.4), 0.1, 1.0), metal);

    // Standing water darkens and polishes.
    var wet = 0.0;
    if stone.state.z > 0.0 {
        wet = stone.state.z * smoothstep(0.42, 0.62, fbm(in.world_position.xyz * 0.55 + 3.0, 3, foot));
    }
    color *= 1.0 - 0.5 * wet;
    rough = mix(rough, 0.05, wet);

    // Bump from the same detail that drives colour (screen-space derivatives).
    let relief = mix(grain * 0.35 - pits * 0.9 - vein * 0.3, fbm(p * 3.5, 2, foot * 3.5) * 1.6, plate) + drift * 0.4;
    let height = relief * stone.params.w * (1.0 - wet) * mix(1.0, 0.35, metal);
    let wp = in.world_position.xyz;
    let n = normalize(pbr.world_normal);
    let sx = dpdx(wp);
    let sy = dpdy(wp);
    let r1 = cross(sy, n);
    let r2 = cross(n, sx);
    let det = dot(sx, r1);
    let grad = sign(det) * (dpdx(height) * r1 + dpdy(height) * r2);
    let bent = abs(det) * n - grad;
    if dot(bent, bent) > 1e-20 {
        pbr.N = normalize(bent);
    }

    let heat = stone.state.x;
    let crack = pow(clamp(ridge, 0.0, 1.0), 40.0) * stone.state.y * (1.0 - metal);
    let flicker = 0.75 + 0.5 * noise(wp * 9.0 + local * 4.0);
    // Broken faces glow through a web of cracks; eyes and windows glow evenly.
    let web = pow(clamp(1.0 - abs(fbm(p * 4.0 + 11.0, 4, foot * 4.0) * 2.0 - 0.95), 0.0, 1.0), 9.0);
    let raw = ember * stone.state.w;
    let hot = ember * heat * flicker * mix(1.0, web * 1.3 + 0.015, stone.state.w) + crack;
    pbr.material.base_color = vec4(mix(color, vec3(0.02), (ember - raw) * 0.8), 1.0);
    pbr.material.perceptual_roughness = mix(rough, 0.85, ember);
    pbr.material.metallic = max(metal * 0.82, plate * stone.skin.z) * (1.0 - ember);
    pbr.material.reflectance = vec3(0.5);
    pbr.diffuse_occlusion = pbr.diffuse_occlusion * ao;
    pbr.specular_occlusion = pbr.specular_occlusion * mix(ao, 1.0, 0.25);
    pbr.material.emissive = vec4(stone.glow.rgb * hot, pbr.material.emissive.a);

    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);
#ifdef PREPASS_PIPELINE
    return deferred_output(in, pbr);
#else
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    if stone.skin.y > 0.5 {
        // Pale light from the high windows, fire around the horizon, dark floor.
        let r = reflect(-pbr.V, pbr.N);
        let windows = vec3(0.34, 0.43, 0.58) * smoothstep(0.0, 0.9, r.y) * (0.7 + 0.3 * sin(atan2(r.z, r.x) * 6.0));
        let fires = vec3(0.85, 0.46, 0.2) * exp(-7.0 * r.y * r.y);
        let shine = pbr.material.metallic * ao * (1.0 - 0.5 * pbr.material.perceptual_roughness);
        out.color += vec4(pbr.material.base_color.rgb * (windows + fires + 0.04) * shine, 0.0);
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
#endif
}
