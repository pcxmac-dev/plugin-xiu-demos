// The ball (scene.rs): a padded leather ball, its surface displaced (shape.rs: the same function on
// the CPU). Each panel is pillowed, its crown on the outer sphere and its sides falling towards its
// seams; along every seam the surface dips into a narrow groove where the stitches are. So its
// outline is gently scalloped where seams cross it, and the light follows the shape.
//
// Drawn per pixel on a quad that covers the ball on the screen, with no texture: each pixel's ray
// (parallel to the one from the camera to the ball's centre, at the size perspective gives the
// ball there, so it is round wherever it is) is marched through the thin shell between the outer
// sphere and the grooves' floor, against the surface's radius in the ray's direction, then the
// crossing is found by halving. A ray that misses gives the outline its anti-aliased edge from how
// near it came. The normal comes from the shape's slopes (the pillow's and the groove's), the
// stitches dimple the groove's floor, and the panels are smooth and glossy: 12 black pentagons, 20
// white hexagons under a clear coat that mirrors a soft box light and the room. Bounded loops,
// uniform arrays and no derivatives: WebGL2's GLSL ES 3.0 runs it.

const PI: f32 = 3.14159265;
const PANELS: i32 = 32;
const PENTAGONS: i32 = 12;
// the march through the shell: at most this many steps (each at least 1/STEPS of the way), then
// the crossing halved down this many times
const STEPS: i32 = 40;
const HALVINGS: i32 = 6;

struct Ball {
    // the camera's place (xyz) and tan(half the vertical field of view) (w)
    eye: vec4<f32>,
    // x: the surface's width over its height, y: a pixel's height in NDC (2 / height),
    // z: 1 when the target is sRGB (colours given in linear light), else 0, w: brightness
    view: vec4<f32>,
    // the centre (xyz) and the outer radius (w), in window heights
    centre: vec4<f32>,
    // the quad that covers the ball on the screen, in NDC: x0, y0, x1, y1
    quad: vec4<f32>,
    // the ball's own axes in the world's (it turns with its spin)
    axis_x: vec4<f32>,
    axis_y: vec4<f32>,
    axis_z: vec4<f32>,
    // x: half a seam's length (the sine of its angle), y: the groove's half width (radians),
    // z: stitches along a seam, w: how far the seams' soft minimum reaches (radians)
    seam: vec4<f32>,
    // in parts of the outer radius: x the pillow's rise, y how far in it rises (radians),
    // z the groove's depth, w the lowest the surface goes (a groove's floor)
    shape: vec4<f32>,
    // the panels in the ball's frame: the unit normal (xyz), the plane's distance (w); the
    // pentagons first
    panels: array<vec4<f32>, 32>,
};

@group(0) @binding(0) var<uniform> ball: Ball;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) index: u32) -> Out {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let p = mix(ball.quad.xy, ball.quad.zw, corners[index]);
    var out: Out;
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.ndc = p;
    return out;
}

// what the surface is made of in a direction (shape.rs's `skin`)
struct Skin {
    own: i32,
    next: i32,
    // the nearest seam: its distance (the sine of the angle) and its plane's unit normal, into
    // this panel
    d1: f32,
    m1: vec3<f32>,
    // the soft minimum of the three nearest seams' distances, and the way it grows
    ds: f32,
    pull: vec3<f32>,
    // the surface's radius there, in parts of the outer radius
    r: f32,
};

fn w_of(i: i32) -> vec3<f32> {
    return ball.panels[i].xyz / ball.panels[i].w;
}

fn pillow(ds: f32) -> f32 {
    let y = 1.0 - clamp(ds / ball.shape.y, 0.0, 1.0);
    return ball.shape.x * (1.0 - y * y * y);
}

// how fast the pillow rises with ds
fn pillow_slope(ds: f32) -> f32 {
    let x = ds / ball.shape.y;
    let y = 1.0 - clamp(x, 0.0, 1.0);
    let inside = step(0.0, x) * step(x, 1.0);
    return 3.0 * ball.shape.x / ball.shape.y * y * y * inside;
}

fn groove(d: f32) -> f32 {
    let x = clamp(d / ball.seam.y, 0.0, 1.0);
    return ball.shape.z * (1.0 - x * x * (3.0 - 2.0 * x));
}

// how fast the surface climbs out of the groove with d
fn groove_slope(d: f32) -> f32 {
    let x = clamp(d / ball.seam.y, 0.0, 1.0);
    return ball.shape.z * 6.0 * x * (1.0 - x) / ball.seam.y;
}

fn skin(u: vec3<f32>) -> Skin {
    // the four panels whose planes the ray meets first, in that order
    var s = vec4<f32>(-1.0e9);
    var id = vec4<i32>(0);
    for (var i = 0; i < PANELS; i++) {
        let v = dot(u, ball.panels[i].xyz) / ball.panels[i].w;
        if v > s.w {
            if v > s.z {
                s.w = s.z;
                id.w = id.z;
                if v > s.y {
                    s.z = s.y;
                    id.z = id.y;
                    if v > s.x {
                        s.y = s.x;
                        id.y = id.x;
                        s.x = v;
                        id.x = i;
                    } else {
                        s.y = v;
                        id.y = i;
                    }
                } else {
                    s.z = v;
                    id.z = i;
                }
            } else {
                s.w = v;
                id.w = i;
            }
        }
    }
    var out: Skin;
    out.own = id.x;
    let w0 = w_of(id.x);
    let others = array<i32, 3>(id.y, id.z, id.w);
    out.d1 = 1.0e9;
    out.next = id.y;
    out.m1 = vec3<f32>(0.0);
    var sum = 0.0;
    var pull = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        let j = others[k];
        let diff = w0 - w_of(j);
        let m = diff / length(diff);
        let d = dot(u, m);
        if d < out.d1 {
            out.d1 = d;
            out.next = j;
            out.m1 = m;
        }
        let e = exp(-d / ball.seam.w);
        sum = sum + e;
        pull = pull + e * m;
    }
    out.ds = -ball.seam.w * log(max(sum, 1.0e-30));
    out.pull = pull / max(sum, 1.0e-30);
    out.r = 1.0 - ball.shape.x + pillow(out.ds) - groove(out.d1);
    return out;
}

// how far the point p (in outer radii from the centre, the ball's frame) is outside the surface,
// along its direction
fn outside(p: vec3<f32>) -> f32 {
    let l = max(length(p), 1.0e-6);
    return l - skin(p / l).r;
}

// linear light as the target takes it: as it is for an sRGB target, else sRGB-encoded
fn encode(c: vec3<f32>) -> vec3<f32> {
    if ball.view.z > 0.5 {
        return c;
    }
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

// Blinn-Phong, normalised: a light from `l` on a surface of normal n seen from v
fn glint(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, shine: f32) -> f32 {
    let h = normalize(l + v);
    return (shine + 8.0) / (8.0 * PI) * pow(max(dot(n, h), 0.0), shine) * max(dot(n, l), 0.0);
}

@fragment
fn fs(input: Out) -> @location(0) vec4<f32> {
    let tan_half = ball.eye.w;
    let centre = ball.centre.xyz;
    let radius = ball.centre.w;
    let towards = centre - ball.eye.xyz;
    // the centre's depth in front of the camera, and its place on the screen (as tangents)
    let depth = towards.z;
    let at = towards.xy / depth;
    // this pixel's place from it, in outer radii (perspective's size at that depth)
    let here = vec2<f32>(input.ndc.x * tan_half * ball.view.x, input.ndc.y * tan_half);
    let q = (here - at) * depth / radius;
    let pixel = ball.view.y * tan_half * depth / radius;
    let b = length(q);
    if b > 1.0 + pixel {
        discard;
    }
    let view = normalize(towards);
    let across_x = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), view));
    let across_y = cross(view, across_x);
    let turn = mat3x3<f32>(ball.axis_x.xyz, ball.axis_y.xyz, ball.axis_z.xyz);
    let to_ball = transpose(turn);
    // the ray in the ball's frame: its direction, and its point nearest the centre
    let dir = to_ball * view;
    let c = to_ball * (q.x * across_x + q.y * across_y);
    let inner = ball.shape.w;

    // march through the shell: from the outer sphere to the grooves' floor (or, a ray that
    // passes above the floor, to where it leaves the outer sphere)
    var hit = false;
    var t = 0.0;
    var nearest = 1.0e9;
    if b < 1.0 {
        let t0 = -sqrt(1.0 - b * b);
        let t_end = select(sqrt(1.0 - b * b), -sqrt(max(inner * inner - b * b, 0.0)), b < inner);
        let least = (t_end - t0) / f32(STEPS);
        t = t0;
        var before = t0;
        for (var i = 0; i < STEPS + 8; i++) {
            let f = outside(c + dir * t);
            nearest = min(nearest, f);
            if f <= 0.0 {
                hit = true;
                break;
            }
            if t >= t_end {
                break;
            }
            before = t;
            t = min(t + max(f * 0.75, least), t_end);
        }
        if hit {
            var lo = before;
            var hi = t;
            for (var k = 0; k < HALVINGS; k++) {
                let mid = 0.5 * (lo + hi);
                if outside(c + dir * mid) <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            t = hi;
        }
    }
    var u: vec3<f32>;
    var coverage = 1.0;
    if hit {
        u = normalize(c + dir * t);
    } else {
        // missed: the outline's last pixel, as near as the ray came to the surface (at its point
        // nearest the centre), and shaded as the surface there
        let away = select(c / max(b, 1.0e-6), to_ball * across_x, b < 1.0e-6);
        nearest = min(nearest, b - skin(away).r);
        coverage = clamp(0.5 - nearest / pixel, 0.0, 1.0);
        if coverage <= 0.0 {
            discard;
        }
        u = away;
    }

    let sk = skin(u);
    let groove_w = ball.seam.y;
    // a pixel's size on the skin, in radians of the ball
    let facing = abs(dot(u, dir));
    let aa = pixel / max(facing, 0.2);
    // the shape's slopes: the pillow's, and the groove's walls (seen small, less than a pixel wide,
    // they fold into the seam's shade)
    let small = smoothstep(0.6, 1.6, groove_w / aa);
    let pull_t = sk.pull - u * dot(u, sk.pull);
    let m1_t = sk.m1 - u * dot(u, sk.m1);
    var grad = pull_t * pillow_slope(sk.ds) + m1_t * (groove_slope(sk.d1) * small);

    // the stitches: along the nearest seam, in its groove, measured the same from either side
    let lo_i = min(sk.own, sk.next);
    let hi_i = max(sk.own, sk.next);
    let n_lo = ball.panels[lo_i].xyz;
    let n_hi = ball.panels[hi_i].xyz;
    let cs = dot(n_lo, n_hi);
    let a_lo = (ball.panels[lo_i].w - cs * ball.panels[hi_i].w) / (1.0 - cs * cs);
    let a_hi = (ball.panels[hi_i].w - cs * ball.panels[lo_i].w) / (1.0 - cs * cs);
    let mid = normalize(a_lo * n_lo + a_hi * n_hi);
    let m_c = normalize(n_lo / ball.panels[lo_i].w - n_hi / ball.panels[hi_i].w);
    let tangent = normalize(cross(m_c, mid));
    let across = dot(u, m_c);
    let half = ball.seam.x;
    let count = ball.seam.z;
    let period = 2.0 * half / count;
    let along = (dot(u, tangent) + half) / period;
    let k = floor(along);
    let f = along - k - 0.5;
    let on_seam = step(0.0, k) * step(k, count - 1.0);
    let dash = 0.22;
    let aa_s = aa / period;
    let lengthwise = 1.0 - smoothstep(dash - aa_s, dash + aa_s, abs(f));
    let reach = groove_w * 0.8;
    let crosswise = 1.0 - smoothstep(reach - aa, reach + aa, abs(across));
    let stitch_shown = smoothstep(2.5, 5.0, period / aa);
    let stitch = lengthwise * crosswise * on_seam * stitch_shown;
    // each stitch a little thread across the groove's floor
    grad = grad + tangent * (sin(f / dash * PI) * 0.25 * stitch);
    let n_ball = normalize(u - grad / sk.r);
    let n = normalize(turn * n_ball);
    let v = -view;

    // the colours: black pentagons, white hexagons, mixed across the seam's middle
    let own_black = sk.own < PENTAGONS;
    let next_black = sk.next < PENTAGONS;
    let black = vec3<f32>(0.012, 0.012, 0.013);
    let white = vec3<f32>(0.84, 0.84, 0.825);
    let own_colour = select(white, black, own_black);
    let next_colour = select(white, black, next_black);
    let albedo = mix(next_colour, own_colour, clamp(0.5 + sk.d1 / (2.0 * max(aa, 1.0e-4)), 0.5, 1.0));

    // shade from the shape: the deeper below the crowns, the less light reaches; darker still on
    // a groove's floor and between the stitches
    let below = clamp((1.0 - sk.r) / (ball.shape.x + ball.shape.z), 0.0, 1.0);
    let floor_ao = mix(0.4, 1.0, smoothstep(0.0, groove_w * 1.2 + aa, sk.d1));
    let ao = (1.0 - 0.45 * pow(below, 1.5)) * floor_ao * (1.0 - 0.35 * stitch);

    // the lights, in the world: a warm key above left in front, a cool fill from the right, a rim
    // behind; an ambient brighter above than below
    let key = normalize(vec3<f32>(-0.45, 0.6, -0.68));
    let fill = normalize(vec3<f32>(0.86, -0.05, -0.5));
    let rim = normalize(vec3<f32>(0.3, 0.42, 0.86));
    let key_colour = vec3<f32>(1.0, 0.97, 0.92) * 2.6;
    let fill_colour = vec3<f32>(0.66, 0.72, 0.85) * 0.9;
    let rim_colour = vec3<f32>(0.75, 0.85, 1.0) * 1.2;
    let ambient = mix(vec3<f32>(0.03, 0.03, 0.03), vec3<f32>(0.16, 0.165, 0.175), 0.5 + 0.5 * n.y);
    let diffuse = (key_colour * max(dot(n, key), 0.0) + fill_colour * max(dot(n, fill), 0.0)
        + rim_colour * 0.4 * max(dot(n, rim), 0.0)) / PI;

    // the clear coat: what it mirrors (a soft box where the key light is, a smaller one for the
    // fill, the room's dim gradient), more of it at a glancing angle
    let refl = reflect(-v, n);
    let n_v = max(dot(n, v), 0.0);
    let fresnel = 0.045 + 0.955 * pow(1.0 - n_v, 5.0);
    let box_key = smoothstep(0.955, 0.985, dot(refl, key));
    let box_fill = smoothstep(0.972, 0.99, dot(refl, fill));
    let room = mix(vec3<f32>(0.015), vec3<f32>(0.3, 0.32, 0.35), smoothstep(-0.25, 0.9, refl.y));
    let mirrored = (room + key_colour * 7.0 * box_key + fill_colour * 3.0 * box_fill) * fresnel;
    // and a broad sheen of the key light, wider on the white leather than the black print
    let shine = select(60.0, 220.0, own_black);
    let sheen = key_colour * glint(n, v, key, shine) * select(0.05, 0.08, own_black);
    let specular = (mirrored + sheen) * mix(0.25, 1.0, ao);
    var colour = albedo * (diffuse + ambient) * ao + specular;

    // dimmer while the shell's text is over it: the brightness given, as the eye sees it
    let brightness = select(ball.view.w, pow(ball.view.w, 2.2), ball.view.z > 0.5);
    let shown = encode(clamp(colour, vec3<f32>(0.0), vec3<f32>(1.0))) * brightness;
    return vec4<f32>(shown * coverage, coverage);
}
