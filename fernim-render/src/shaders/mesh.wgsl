// Triangles in space, lit from the camera and by the lights of the scene. All the colors of
// the vertices are in sRGB and are blended like that, as those of gradients.

// Where the light of the camera comes from, in its axes: from a bit above and to the left.
const TOWARDS_LIGHT: vec3<f32> = vec3<f32>(-0.3, 0.4, 1.0);

// How sharp what shines is.
const GLOSS: f32 = 48.0;

// The lights on a vertex, from the row that it says. Everything is in the space of the camera.
// First there are two rows:
//   the light that comes from everywhere, and how much comes from the camera
//   the inverse of how far the camera is, and how many lights there are
// And then eight for each light, a Lamp:
//   0: its color, and the inverse of the square of its reach
//   1: where it is, and 1; or towards where it is, and 0
//   2: its axis and its edge: what the cosine of a direction gives is how much goes there
//   3: the first image of its shadow, or -1; how soft it is; the size of a pixel of it, and
//      whether something in it is seen through
//   4 to 6: from the space of the camera to that of the light
//   7: from there to the images: see `caster`
@group(0) @binding(2) var<storage, read> lights: array<vec4<f32>>;
@group(0) @binding(3) var shadow_map: texture_depth_2d_array;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;

// The images that paint a mesh, or the same one twice. They have linear light, premultiplied by
// their alpha.
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;
@group(2) @binding(0) var other_image: texture_2d<f32>;
@group(2) @binding(1) var other_smoothly: sampler;

struct VsIn {
    @location(0) clip: vec4<f32>,
    // sRGB, not premultiplied
    @location(1) color: vec4<f32>,
    // in the axes of the camera, or zero if it is not known
    @location(2) normal: vec3<f32>,
    @location(3) t: f32,
    @location(4) stops: vec2<u32>,
    // in the space of the camera
    @location(5) at: vec3<f32>,
    @location(6) shine: f32,
    @location(7) lit: u32,
    // in the images, if there are
    @location(8) place: vec2<f32>,
}

struct VsOut {
    // what only writes depth and what comes after it with its color have to be at the same place
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) t: f32,
    @location(3) @interpolate(flat) stops: vec2<u32>,
    @location(4) at: vec3<f32>,
    @location(5) shine: f32,
    @location(6) @interpolate(flat) lit: u32,
    @location(7) place: vec2<f32>,
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    return VsOut(v.clip, v.color, v.normal, v.t, v.stops, v.at, v.shine, v.lit, v.place);
}

// 1 if the light at row `lamp` gets to `q`, in its space, and 0 if there is something before.
fn caster(lamp: u32, q: vec3<f32>) -> f32 {
    let to = lights[lamp + 7u];
    var layer = i32(lights[lamp + 3u].x);
    var at: vec2<f32>;
    var depth: f32;
    if to.w == 0.0 {
        // from a direction
        at = q.xy * to.x;
        depth = 1.0 + q.z * to.y;
    } else {
        // from a point: ahead, or to the side of a cube where it is
        var ahead = -q.z;
        var side = q.xy;
        if to.w > 1.0 {
            let size = abs(q);
            var axis = 2;
            ahead = q.z;
            if size.x >= size.y && size.x >= size.z {
                axis = 0;
                ahead = q.x;
                side = q.yz;
            } else if size.y >= size.z {
                axis = 1;
                ahead = q.y;
                side = q.zx;
            }
            layer += 2 * axis + select(0, 1, ahead < 0.0);
            ahead = abs(ahead);
        }
        if ahead <= 0.0 {
            return 1.0;
        }
        at = side / ahead * to.x;
        depth = to.y + to.z / ahead;
    }
    // more is nearer
    let place = vec2<f32>(0.5 + at.x, 0.5 - at.y);
    return textureSampleCompareLevel(
        shadow_map, shadow_sampler, place, layer, clamp(depth, 0.0, 1.0)
    );
}

// How much of the light at row `lamp` gets to `at`, on a surface with this normal: the mean
// of what gets to a disc on it that is seen round from the light.
fn lit_part(lamp: u32, at: vec3<f32>, normal: vec3<f32>) -> f32 {
    let shadow = lights[lamp + 3u];
    if shadow.x < 0.0 {
        return 1.0;
    }
    let turn = mat3x3<f32>(
        lights[lamp + 4u].xyz, lights[lamp + 5u].xyz, lights[lamp + 6u].xyz
    );
    let start = vec3<f32>(lights[lamp + 4u].w, lights[lamp + 5u].w, lights[lamp + 6u].w);
    var q = at * turn + start;
    let n = normalize(normal * turn);
    var toward = vec3<f32>(0.0, 0.0, 1.0);
    var texel = shadow.z;
    if lights[lamp + 7u].w > 0.0 {
        let far = length(q);
        toward = -q / max(far, 1e-6);
        texel *= far;
    }
    let radius = max(shadow.y, 1.5 * texel);
    let facing = max(dot(n, toward), 1e-3);
    // off the surface, which is only as exact as the pixels of the image
    q += n * 2.0 * texel + toward * texel;
    // The disc is on the surface, and only seems round from the light. If that is seen too steep
    // it is a line there, so that it does not go too far.
    let other = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(toward.x) > 0.7);
    let slope = n - toward * dot(n, toward);
    let steep = length(slope);
    let is_steep = steep > 1e-3;
    let up = select(normalize(cross(toward, other)), slope / max(steep, 1e-3), is_steep);
    let right = cross(up, toward);
    let height = min(1.0, 10.0 * facing / max(steep, 1e-3));
    let along = (up - toward * (steep / facing)) * height;
    var sum = 0.0;
    // first some all over it: in most places all of them say the same
    for (var turn_of = 0u; turn_of < 4u; turn_of++) {
        for (var i = 0u; i < 16u; i++) {
            let k = f32(4u * i + 3u - turn_of);
            let angle = k * 2.3999632;
            let far = sqrt((k + 0.5) / 64.0) * radius;
            sum += caster(lamp, q + (right * cos(angle) + along * sin(angle)) * far);
        }
        if turn_of == 0u && shadow.w == 0.0 && (sum <= 0.0 || sum >= 16.0) {
            return sum / 16.0;
        }
    }
    return sum / 64.0;
}

// The color of the paint, in linear light and premultiplied.
fn painted(v: VsOut) -> vec4<f32> {
    if v.stops.y > 0u {
        return gradient(v.t, v.stops.x, v.stops.y, v.color.a);
    }
    return vec4<f32>(srgb_to_linear(v.color.rgb) * v.color.a, v.color.a);
}

@fragment
fn fs_main(v: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return lighted(painted(v), v, front);
}

// The color of a point of an image in sRGB, premultiplied, if the image is this part of all.
fn part_of(point: vec4<f32>, part: f32) -> vec4<f32> {
    let color = linear_to_srgb(point.rgb / max(point.a, 1e-6));
    return vec4<f32>(color, 1.0) * point.a * part;
}

// The same if there are images in the paint.
fn painted_with_images(v: VsOut) -> vec4<f32> {
    let parts = stops[v.stops.x].color;
    let first = textureSample(image, smoothly, v.place);
    let second = textureSample(other_image, other_smoothly, v.place);
    if parts.y == 0.0 && v.color.a == 0.0 {
        return first * parts.x;
    }
    // the parts are blended in sRGB, as any two colors
    var rest = v.color;
    if v.stops.y > 0u {
        rest = gradient_color(v.t, v.stops.x + 1u, v.stops.y);
        rest.a *= v.color.a;
    }
    let all = part_of(first, parts.x) + part_of(second, parts.y)
        + vec4<f32>(rest.rgb, 1.0) * rest.a;
    let color = srgb_to_linear(all.rgb / max(all.a, 1e-6)) * all.a;
    return vec4<f32>(color, all.a);
}

@fragment
fn fs_images(v: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return lighted(painted_with_images(v), v, front);
}

// This color, premultiplied, with the lights on it.
fn lighted(color: vec4<f32>, v: VsOut, front: bool) -> vec4<f32> {
    let base = lights[v.lit];
    let more = lights[v.lit + 1u];
    let eye = normalize(vec3<f32>(-more.x * v.at.xy, 1.0 - more.x * v.at.z));
    // both sides are lit: the normal is that of the side that is seen
    var normal = vec3<f32>(0.0, 0.0, 1.0);
    let size = length(v.normal);
    if size > 0.0 {
        normal = select(-v.normal, v.normal, front) / size;
    }
    let towards = normalize(TOWARDS_LIGHT);
    let facing = max(dot(normal, towards), 0.0);
    var light = base.rgb + base.w * facing;
    var shine = vec3<f32>(0.0);
    if v.shine > 0.0 && facing > 0.0 {
        let half_way = max(dot(normal, normalize(towards + eye)), 0.0);
        shine = vec3<f32>(base.w * pow(half_way, GLOSS));
    }
    let count = u32(more.y);
    for (var i = 0u; i < count; i++) {
        let lamp = v.lit + 2u + 8u * i;
        let lamp_color = lights[lamp];
        let place = lights[lamp + 1u];
        let way = place.xyz - v.at * place.w;
        let far = dot(way, way);
        if far == 0.0 {
            continue;
        }
        let to_lamp = way / sqrt(far);
        let faces = dot(normal, to_lamp);
        let axis = lights[lamp + 2u];
        let inside = clamp(axis.w - dot(axis.xyz, to_lamp), 0.0, 1.0);
        let left = max(1.0 - far * place.w * lamp_color.w, 0.0);
        var amount = inside * inside * (3.0 - 2.0 * inside) * left * left;
        if faces <= 0.0 || amount <= 0.0 {
            continue;
        }
        amount *= lit_part(lamp, v.at, normal);
        light += lamp_color.rgb * amount * faces;
        if v.shine > 0.0 {
            let half_way = max(dot(normal, normalize(to_lamp + eye)), 0.0);
            shine += lamp_color.rgb * amount * pow(half_way, GLOSS);
        }
    }
    let seen = color.rgb * light + shine * v.shine * color.a;
    return vec4<f32>(min(seen, vec3<f32>(color.a)), color.a);
}
