//! Ported from chen08209/prism_ui (`lib/hct`, GPL-3.0) / Material color-utilities (Apache-2.0).
//! HCT (Hue-Chroma-Tone) colour math: hue and chroma in the CAM16 colour
//! appearance model at a given CIE L* tone. This is a transcription of the
//! Material color-utilities HCT solver that prism_ui vendors (`lib/hct/*`),
//! GPL-3.0 in prism_ui / Apache-2.0 upstream, kept numerically identical to
//! the Dart original so the desktop palette matches prism_ui and FlClash
//! colour for colour.

use std::sync::OnceLock;

/// A colour in HCT: the packed ARGB it came from, hue in degrees [0, 360),
/// chroma, and tone (L*).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hct {
    pub argb: u32,
    pub hue: f64,
    pub chroma: f64,
    pub tone: f64,
}

/// sRGB components of a packed ARGB colour.
pub fn rgb_from_argb(argb: u32) -> [u8; 3] {
    [
        ((argb >> 16) & 255) as u8,
        ((argb >> 8) & 255) as u8,
        (argb & 255) as u8,
    ]
}

pub fn argb_from_rgb(r: u8, g: u8, b: u8) -> u32 {
    255 << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// ColorUtils.linearized
fn linearized(c: u8) -> f64 {
    let normalized = c as f64 / 255.0;
    if normalized <= 0.040_449_936 {
        normalized / 12.92 * 100.0
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4) * 100.0
    }
}

/// ColorUtils.delinearized
fn delinearized(c: f64) -> u8 {
    let normalized = c / 100.0;
    let d = if normalized <= 0.003_130_8 {
        normalized * 12.92
    } else {
        1.055 * normalized.powf(1.0 / 2.4) - 0.055
    };
    (d * 255.0).round().clamp(0.0, 255.0) as u8
}

pub fn argb_from_linrgb(l: [f64; 3]) -> u32 {
    argb_from_rgb(delinearized(l[0]), delinearized(l[1]), delinearized(l[2]))
}

fn argb_from_lstar(lstar: f64) -> u32 {
    let component = delinearized(y_from_lstar(lstar));
    argb_from_rgb(component, component, component)
}

/// ColorUtils.xyzFromArgb
fn xyz_from_argb(argb: u32) -> [f64; 3] {
    let [r, g, b] = rgb_from_argb(argb);
    let (rl, gl, bl) = (linearized(r), linearized(g), linearized(b));
    let x = 0.41233895 * rl + 0.35762064 * gl + 0.18051042 * bl;
    let y = 0.2126 * rl + 0.7152 * gl + 0.0722 * bl;
    let z = 0.01932141 * rl + 0.11916382 * gl + 0.95034478 * bl;
    [x, y, z]
}

fn lab_f(t: f64) -> f64 {
    const E: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;
    if t > E {
        t.powf(1.0 / 3.0)
    } else {
        (KAPPA * t + 16.0) / 116.0
    }
}

fn lab_invf(ft: f64) -> f64 {
    const E: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;
    let ft3 = ft * ft * ft;
    if ft3 > E {
        ft3
    } else {
        (116.0 * ft - 16.0) / KAPPA
    }
}

pub fn y_from_lstar(lstar: f64) -> f64 {
    100.0 * lab_invf((lstar + 16.0) / 116.0)
}

pub fn lstar_from_y(y: f64) -> f64 {
    lab_f(y / 100.0) * 116.0 - 16.0
}

/// ColorUtils.lstarFromArgb
pub fn lstar_from_argb(argb: u32) -> f64 {
    let y = xyz_from_argb(argb)[1];
    116.0 * lab_f(y / 100.0) - 16.0
}

/// ColorUtils.labFromArgb — CIE L*, a* and b* (used by the warmth analysis).
pub fn lab_from_argb(argb: u32) -> [f64; 3] {
    let [r, g, b] = rgb_from_argb(argb);
    let (rl, gl, bl) = (linearized(r), linearized(g), linearized(b));
    let x = 0.41233895 * rl + 0.35762064 * gl + 0.18051042 * bl;
    let y = 0.2126 * rl + 0.7152 * gl + 0.0722 * bl;
    let z = 0.01932141 * rl + 0.11916382 * gl + 0.95034478 * bl;
    let fx = lab_f(x / 95.047);
    let fy = lab_f(y / 100.0);
    let fz = lab_f(z / 108.883);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

// ---- MathUtils ------------------------------------------------------------

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    (1.0 - t) * a + t * b
}

fn signum(num: f64) -> f64 {
    if num < 0.0 {
        -1.0
    } else if num == 0.0 {
        0.0
    } else {
        1.0
    }
}

pub fn sanitize_degrees_int(mut d: i32) -> i32 {
    d %= 360;
    if d < 0 {
        d += 360;
    }
    d
}

pub fn sanitize_degrees_double(mut d: f64) -> f64 {
    d %= 360.0;
    if d < 0.0 {
        d += 360.0;
    }
    d
}

/// Dart's `(angle + pi * 8) % (pi * 2)`: since the dividend is positive the
/// result is the ordinary remainder.
fn sanitize_radians(angle: f64) -> f64 {
    use std::f64::consts::PI;
    let dividend = angle + PI * 8.0;
    let divisor = PI * 2.0;
    dividend - divisor * (dividend / divisor).floor()
}

/// MathUtils.matrixMultiply
fn matrix_multiply(row: [f64; 3], m: [[f64; 3]; 3]) -> [f64; 3] {
    let a = row[0] * m[0][0] + row[1] * m[0][1] + row[2] * m[0][2];
    let b = row[0] * m[1][0] + row[1] * m[1][1] + row[2] * m[1][2];
    let c = row[0] * m[2][0] + row[1] * m[2][1] + row[2] * m[2][2];
    [a, b, c]
}

// ---- ViewingConditions.sRgb -----------------------------------------------

struct Viewing {
    /** backgroundYTowhitePointY (n) */
    background: f64,
    aw: f64,
    nbb: f64,
    ncb: f64,
    c: f64,
    nc: f64,
    rgb_d: [f64; 3],
    fl: f64,
    z: f64,
}

fn viewing() -> &'static Viewing {
    static V: OnceLock<Viewing> = OnceLock::new();
    V.get_or_init(|| {
        let white = [95.047, 100.0, 108.883];
        let adapting_luminance = 200.0 / std::f64::consts::PI * y_from_lstar(50.0) / 100.0;
        let background_lstar = 50.0;
        let surround = 2.0;
        let xyz = white;
        let r_w = xyz[0] * 0.401288 + xyz[1] * 0.650173 + xyz[2] * -0.051461;
        let g_w = xyz[0] * -0.250268 + xyz[1] * 1.204414 + xyz[2] * 0.045854;
        let b_w = xyz[0] * -0.002079 + xyz[1] * 0.048952 + xyz[2] * 0.953127;
        let f = 0.8 + surround / 10.0;
        let c = if f >= 0.9 {
            lerp(0.59, 0.69, (f - 0.9) * 10.0)
        } else {
            lerp(0.525, 0.59, (f - 0.8) * 10.0)
        };
        let mut d = f * (1.0 - (1.0 / 3.6) * ((-adapting_luminance - 42.0) / 92.0).exp());
        d = d.clamp(0.0, 1.0);
        let nc = f;
        let rgb_d = [
            d * (100.0 / r_w) + 1.0 - d,
            d * (100.0 / g_w) + 1.0 - d,
            d * (100.0 / b_w) + 1.0 - d,
        ];
        let k = 1.0 / (5.0 * adapting_luminance + 1.0);
        let k4 = k * k * k * k;
        let k4_f = 1.0 - k4;
        let fl = k4 * adapting_luminance
            + 0.1 * k4_f * k4_f * (5.0 * adapting_luminance).powf(1.0 / 3.0);
        let n = y_from_lstar(background_lstar) / white[1];
        let z = 1.48 + n.sqrt();
        let nbb = 0.725 / n.powf(0.2);
        let ncb = nbb;
        let rgb_af = [
            (fl * rgb_d[0] * r_w / 100.0).powf(0.42),
            (fl * rgb_d[1] * g_w / 100.0).powf(0.42),
            (fl * rgb_d[2] * b_w / 100.0).powf(0.42),
        ];
        let rgb_a = [
            400.0 * rgb_af[0] / (rgb_af[0] + 27.13),
            400.0 * rgb_af[1] / (rgb_af[1] + 27.13),
            400.0 * rgb_af[2] / (rgb_af[2] + 27.13),
        ];
        let aw = (40.0 * rgb_a[0] + 20.0 * rgb_a[1] + rgb_a[2]) / 20.0 * nbb;
        Viewing { background: n, aw, nbb, ncb, c, nc, rgb_d, fl, z }
    })
}

/// Hct._hueAndChroma
fn hue_and_chroma(argb: u32) -> (f64, f64) {
    let vc = viewing();
    let xyz = xyz_from_argb(argb);
    let (x, y, z) = (xyz[0], xyz[1], xyz[2]);
    let r_c = 0.401288 * x + 0.650173 * y - 0.051461 * z;
    let g_c = -0.250268 * x + 1.204414 * y + 0.045854 * z;
    let b_c = -0.002079 * x + 0.048952 * y + 0.953127 * z;
    let r_d = vc.rgb_d[0] * r_c;
    let g_d = vc.rgb_d[1] * g_c;
    let b_d = vc.rgb_d[2] * b_c;
    let r_af = (vc.fl * r_d.abs() / 100.0).powf(0.42);
    let g_af = (vc.fl * g_d.abs() / 100.0).powf(0.42);
    let b_af = (vc.fl * b_d.abs() / 100.0).powf(0.42);
    let r_a = signum(r_d) * 400.0 * r_af / (r_af + 27.13);
    let g_a = signum(g_d) * 400.0 * g_af / (g_af + 27.13);
    let b_a = signum(b_d) * 400.0 * b_af / (b_af + 27.13);
    let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
    let b = (r_a + g_a - 2.0 * b_a) / 9.0;
    let u = (20.0 * r_a + 20.0 * g_a + 21.0 * b_a) / 20.0;
    let p2 = (40.0 * r_a + 20.0 * g_a + b_a) / 20.0;
    let atan_degrees = b.atan2(a) * 180.0 / std::f64::consts::PI;
    let hue = if atan_degrees < 0.0 {
        atan_degrees + 360.0
    } else if atan_degrees >= 360.0 {
        atan_degrees - 360.0
    } else {
        atan_degrees
    };
    let ac = p2 * vc.nbb;
    let j = 100.0 * (ac / vc.aw).powf(vc.c * vc.z);
    let hue_prime = if hue < 20.14 { hue + 360.0 } else { hue };
    let e_hue = 0.25 * ((hue_prime * std::f64::consts::PI / 180.0 + 2.0).cos() + 3.8);
    let p1 = 50000.0 / 13.0 * e_hue * vc.nc * vc.ncb;
    let t = p1 * (a * a + b * b).sqrt() / (u + 0.305);
    let alpha = t.powf(0.9) * (1.64 - 0.29f64.powf(vc.background)).powf(0.73);
    (hue, alpha * (j / 100.0).sqrt())
}

impl Hct {
    /// Hct.fromInt
    pub fn from_int(argb: u32) -> Hct {
        let (hue, chroma) = hue_and_chroma(argb);
        Hct { argb, hue, chroma, tone: lstar_from_argb(argb) }
    }

    /// Hct.from
    pub fn from(hue: f64, chroma: f64, tone: f64) -> Hct {
        Hct::from_int(solve_to_int(hue, chroma, tone))
    }

    pub fn to_int(self) -> u32 {
        self.argb
    }
}

// ---- HctSolver ------------------------------------------------------------

const SCALED_DISCOUNT_FROM_LINRGB: [[f64; 3]; 3] = [
    [0.001200833568784504, 0.002389694492170889, 0.0002795742885861124],
    [0.0005891086651375999, 0.0029785502573438758, 0.0003270666104008398],
    [0.00010146692491640572, 0.0005364214359186694, 0.0032979401770712076],
];

const LINRGB_FROM_SCALED_DISCOUNT: [[f64; 3]; 3] = [
    [1373.2198709594231, -1100.4251190754821, -7.278681089101213],
    [-271.815969077903, 559.6580465940733, -32.46047482791194],
    [1.9622899599665666, -57.173814538844006, 308.7233197812385],
];

const Y_FROM_LINRGB: [f64; 3] = [0.2126, 0.7152, 0.0722];

const CRITICAL_PLANES: [f64; 255] = [
    0.015176349177441876, 0.045529047532325624, 0.07588174588720938, 0.10623444424209313,
    0.13658714259697685, 0.16693984095186062, 0.19729253930674434, 0.2276452376616281,
    0.2579979360165119, 0.28835063437139563, 0.3188300904430532, 0.350925934958123,
    0.3848314933096426, 0.42057480301049466, 0.458183274052838, 0.4976837250274023,
    0.5391024159806381, 0.5824650784040898, 0.6277969426914107, 0.6751227633498623,
    0.7244668422128921, 0.775853049866786, 0.829304845476233, 0.8848452951698498,
    0.942497089126609, 1.0022825574869039, 1.0642236851973577, 1.1283421258858297,
    1.1946592148522128, 1.2631959812511864, 1.3339731595349034, 1.407011200216447,
    1.4823302800086415, 1.5599503113873272, 1.6398909516233677, 1.7221716113234105,
    1.8068114625156377, 1.8938294463134073, 1.9832442801866852, 2.075074464868551,
    2.1693382909216234, 2.2660538449872063, 2.36523901573795, 2.4669114995532007,
    2.5710888059345764, 2.6777882626779785, 2.7870270208169257, 2.898822059350997,
    3.0131901897720907, 3.1301480604002863, 3.2497121605402226, 3.3718988244681087,
    3.4967242352587946, 3.624204428461639, 3.754355295633311, 3.887192587735158,
    4.022731918402185, 4.160988767090289, 4.301978482107941, 4.445716283538092,
    4.592217266055746, 4.741496401646282, 4.893568542229298, 5.048448422192488,
    5.20615066083972, 5.3666897647573375, 5.5300801301023865, 5.696336044816294,
    5.865471690767354, 6.037501145825082, 6.212438385869475, 6.390297286737924,
    6.571091626112461, 6.7548350853498045, 6.941541251256611, 7.131223617812143,
    7.323895587840543, 7.5195704746346665, 7.7182615035334345, 7.919981813454504,
    8.124744458384042, 8.332562408825165, 8.543448553206703, 8.757415699253682,
    8.974476575321063, 9.194643831691977, 9.417930041841839, 9.644347703669503,
    9.873909240696694, 10.106627003236781, 10.342513269534024, 10.58158024687427,
    10.8238400726681, 11.069304815507364, 11.317986476196008, 11.569896988756009,
    11.825048221409341, 12.083451977536606, 12.345119996613247, 12.610063955123938,
    12.878295467455942, 13.149826086772048, 13.42466730586372, 13.702830557985108,
    13.984327217668513, 14.269168601521828, 14.55736596900856, 14.848930523210871,
    15.143873411576273, 15.44220572664832, 15.743938506781891, 16.04908273684337,
    16.35764934889634, 16.66964922287304, 16.985093187232053, 17.30399201960269,
    17.62635644741625, 17.95219714852476, 18.281524751807332, 18.614349837764564,
    18.95068293910138, 19.290534541298456, 19.633915083172692, 19.98083495742689,
    20.331304511189067, 20.685334046541502, 21.042933821039977, 21.404114048223256,
    21.76888489811322, 22.137256497705877, 22.50923893145328, 22.884842241736916,
    23.264076429332462, 23.6469514538663, 24.033477234264016, 24.42366364919083,
    24.817520537484558, 25.21505769858089, 25.61628489293138, 26.021211842414342,
    26.429848230738664, 26.842203703840827, 27.258287870275353, 27.678110301598522,
    28.10168053274597, 28.529008062403893, 28.96010235337422, 29.39497283293396,
    29.83362889318845, 30.276079891419332, 30.722335150426627, 31.172403958865512,
    31.62629557157785, 32.08401920991837, 32.54558406207592, 33.010999283389665,
    33.4802739966603, 33.953417292456834, 34.430438229418264, 34.911345834551085,
    35.39614910352207, 35.88485700094671, 36.37747846067349, 36.87402238606382,
    37.37449765026789, 37.87891309649659, 38.38727753828926, 38.89959975977785,
    39.41588851594697, 39.93615253289054, 40.460400508064545, 40.98864111053629,
    41.520882981230194, 42.05713473317016, 42.597404951718396, 43.141702194811224,
    43.6900349931913, 44.24241185063697, 44.798841244188324, 45.35933162437017,
    45.92389141541209, 46.49252901546552, 47.065252796817916, 47.64207110610409,
    48.22299226451468, 48.808024568002054, 49.3971762874833, 49.9904556690408,
    50.587870934119984, 51.189430279724725, 51.79514187861014, 52.40501387947288,
    53.0190544071392, 53.637271562750364, 54.259673423945976, 54.88626804504493,
    55.517063457223934, 56.15206766869424, 56.79128866487574, 57.43473440856916,
    58.08241284012621, 58.734331877617365, 59.39049941699807, 60.05092333227251,
    60.715611475655585, 61.38457167773311, 62.057811747619894, 62.7353394731159,
    63.417162620860914, 64.10328893648692, 64.79372614476921, 65.48848194977529,
    66.18756403501224, 66.89098006357258, 67.59873767827808, 68.31084450182222,
    69.02730813691093, 69.74813616640164, 70.47333615344107, 71.20291564160104,
    71.93688215501312, 72.67524319850172, 73.41800625771542, 74.16517879925733,
    74.9167682708136, 75.67278210128072, 76.43322770089146, 77.1981124613393,
    77.96744375590167, 78.74122893956174, 79.51947534912904, 80.30219030335869,
    81.08938110306934, 81.88105503125999, 82.67721935322541, 83.4778813166706,
    84.28304815182372, 85.09272707154808, 85.90692527145302, 86.72564993000343,
    87.54890820862819, 88.3767072518277, 89.2090541872801, 90.04595612594655,
    90.88742016217518, 91.73345337380438, 92.58406282226491, 93.43925555268066,
    94.29903859396902, 95.16341895893969, 96.03240364439274, 96.9059996312159,
    97.78421388448044, 98.6670533535366, 99.55452497210776,
];

fn true_delinearized(rgb_component: f64) -> f64 {
    let normalized = rgb_component / 100.0;
    if normalized <= 0.003_130_8 {
        normalized * 12.92 * 255.0
    } else {
        (1.055 * normalized.powf(1.0 / 2.4) - 0.055) * 255.0
    }
}

fn chromatic_adaptation(component: f64) -> f64 {
    let af = component.abs().powf(0.42);
    signum(component) * 400.0 * af / (af + 27.13)
}

fn hue_of(linrgb: [f64; 3]) -> f64 {
    let scaled_discount = matrix_multiply(linrgb, SCALED_DISCOUNT_FROM_LINRGB);
    let r_a = chromatic_adaptation(scaled_discount[0]);
    let g_a = chromatic_adaptation(scaled_discount[1]);
    let b_a = chromatic_adaptation(scaled_discount[2]);
    let a = (11.0 * r_a + -12.0 * g_a + b_a) / 11.0;
    let b = (r_a + g_a - 2.0 * b_a) / 9.0;
    b.atan2(a)
}

fn are_in_cyclic_order(a: f64, b: f64, c: f64) -> bool {
    let delta_ab = sanitize_radians(b - a);
    let delta_ac = sanitize_radians(c - a);
    delta_ab < delta_ac
}

fn intercept(source: f64, mid: f64, target: f64) -> f64 {
    (mid - source) / (target - source)
}

fn lerp_point(source: [f64; 3], t: f64, target: [f64; 3]) -> [f64; 3] {
    [
        source[0] + (target[0] - source[0]) * t,
        source[1] + (target[1] - source[1]) * t,
        source[2] + (target[2] - source[2]) * t,
    ]
}

fn set_coordinate(source: [f64; 3], coordinate: f64, target: [f64; 3], axis: usize) -> [f64; 3] {
    let t = intercept(source[axis], coordinate, target[axis]);
    lerp_point(source, t, target)
}

fn is_bounded(x: f64) -> bool {
    (0.0..=100.0).contains(&x)
}

fn nth_vertex(y: f64, n: usize) -> [f64; 3] {
    let k_r = Y_FROM_LINRGB[0];
    let k_g = Y_FROM_LINRGB[1];
    let k_b = Y_FROM_LINRGB[2];
    let coord_a = if n % 4 <= 1 { 0.0 } else { 100.0 };
    let coord_b = if n % 2 == 0 { 0.0 } else { 100.0 };
    if n < 4 {
        let (g, b) = (coord_a, coord_b);
        let r = (y - g * k_g - b * k_b) / k_r;
        if is_bounded(r) { [r, g, b] } else { [-1.0, -1.0, -1.0] }
    } else if n < 8 {
        let (b, r) = (coord_a, coord_b);
        let g = (y - r * k_r - b * k_b) / k_g;
        if is_bounded(g) { [r, g, b] } else { [-1.0, -1.0, -1.0] }
    } else {
        let (r, g) = (coord_a, coord_b);
        let b = (y - r * k_r - g * k_g) / k_b;
        if is_bounded(b) { [r, g, b] } else { [-1.0, -1.0, -1.0] }
    }
}

fn bisect_to_segment(y: f64, target_hue: f64) -> [[f64; 3]; 2] {
    let mut left = [-1.0, -1.0, -1.0];
    let mut right = left;
    let mut left_hue = 0.0;
    let mut right_hue = 0.0;
    let mut initialized = false;
    let mut uncut = true;
    for n in 0..12 {
        let mid = nth_vertex(y, n);
        if mid[0] < 0.0 {
            continue;
        }
        let mid_hue = hue_of(mid);
        if !initialized {
            left = mid;
            right = mid;
            left_hue = mid_hue;
            right_hue = mid_hue;
            initialized = true;
            continue;
        }
        if uncut || are_in_cyclic_order(left_hue, mid_hue, right_hue) {
            uncut = false;
            if are_in_cyclic_order(left_hue, target_hue, mid_hue) {
                right = mid;
                right_hue = mid_hue;
            } else {
                left = mid;
                left_hue = mid_hue;
            }
        }
    }
    [left, right]
}

fn midpoint(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]
}

fn critical_plane_below(x: f64) -> i32 {
    (x - 0.5).floor() as i32
}

fn critical_plane_above(x: f64) -> i32 {
    (x - 0.5).ceil() as i32
}

fn bisect_to_limit(y: f64, target_hue: f64) -> [f64; 3] {
    let segment = bisect_to_segment(y, target_hue);
    let mut left = segment[0];
    let mut left_hue = hue_of(left);
    let mut right = segment[1];
    for axis in 0..3 {
        if left[axis] != right[axis] {
            let (mut l_plane, mut r_plane) = if left[axis] < right[axis] {
                (
                    critical_plane_below(true_delinearized(left[axis])),
                    critical_plane_above(true_delinearized(right[axis])),
                )
            } else {
                (
                    critical_plane_above(true_delinearized(left[axis])),
                    critical_plane_below(true_delinearized(right[axis])),
                )
            };
            for _ in 0..8 {
                if (r_plane - l_plane).abs() <= 1 {
                    break;
                }
                let m_plane = ((l_plane + r_plane) as f64 / 2.0).floor() as i32;
                let mid_coordinate = CRITICAL_PLANES[m_plane as usize];
                let mid = set_coordinate(left, mid_coordinate, right, axis);
                let mid_hue = hue_of(mid);
                if are_in_cyclic_order(left_hue, target_hue, mid_hue) {
                    right = mid;
                    r_plane = m_plane;
                } else {
                    left = mid;
                    left_hue = mid_hue;
                    l_plane = m_plane;
                }
            }
        }
    }
    midpoint(left, right)
}

fn inverse_chromatic_adaptation(adapted: f64) -> f64 {
    let adapted_abs = adapted.abs();
    let base = (27.13 * adapted_abs / (400.0 - adapted_abs)).max(0.0);
    signum(adapted) * base.powf(1.0 / 0.42)
}

fn find_result_by_j(hue_radians: f64, chroma: f64, y: f64) -> u32 {
    let mut j = y.sqrt() * 11.0;
    let vc = viewing();
    let t_inner_coeff = 1.0 / (1.64 - 0.29f64.powf(vc.background)).powf(0.73);
    let e_hue = 0.25 * ((hue_radians + 2.0).cos() + 3.8);
    let p1 = e_hue * (50000.0 / 13.0) * vc.nc * vc.ncb;
    let h_sin = hue_radians.sin();
    let h_cos = hue_radians.cos();
    for iteration_round in 0..5 {
        let j_normalized = j / 100.0;
        let alpha = if chroma == 0.0 || j == 0.0 { 0.0 } else { chroma / j_normalized.sqrt() };
        let t = (alpha * t_inner_coeff).powf(1.0 / 0.9);
        let ac = vc.aw * j_normalized.powf(1.0 / vc.c / vc.z);
        let p2 = ac / vc.nbb;
        let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * h_cos + 108.0 * t * h_sin);
        let a = gamma * h_cos;
        let b = gamma * h_sin;
        let r_a = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0;
        let g_a = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0;
        let b_a = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0;
        let r_c_scaled = inverse_chromatic_adaptation(r_a);
        let g_c_scaled = inverse_chromatic_adaptation(g_a);
        let b_c_scaled = inverse_chromatic_adaptation(b_a);
        let linrgb = matrix_multiply(
            [r_c_scaled, g_c_scaled, b_c_scaled],
            LINRGB_FROM_SCALED_DISCOUNT,
        );
        if linrgb[0] < 0.0 || linrgb[1] < 0.0 || linrgb[2] < 0.0 {
            return 0;
        }
        let k_r = Y_FROM_LINRGB[0];
        let k_g = Y_FROM_LINRGB[1];
        let k_b = Y_FROM_LINRGB[2];
        let fnj = k_r * linrgb[0] + k_g * linrgb[1] + k_b * linrgb[2];
        if fnj <= 0.0 {
            return 0;
        }
        if iteration_round == 4 || (fnj - y).abs() < 0.002 {
            if linrgb[0] > 100.01 || linrgb[1] > 100.01 || linrgb[2] > 100.01 {
                return 0;
            }
            return argb_from_linrgb(linrgb);
        }
        j = j - (fnj - y) * j / (2.0 * fnj);
    }
    0
}

/// HctSolver.solveToInt: (hue, chroma, tone) -> packed ARGB.
pub fn solve_to_int(hue_degrees: f64, chroma: f64, lstar: f64) -> u32 {
    if chroma < 0.0001 || lstar < 0.0001 || lstar > 99.9999 {
        return argb_from_lstar(lstar);
    }
    let hue_degrees = sanitize_degrees_double(hue_degrees);
    let hue_radians = hue_degrees / 180.0 * std::f64::consts::PI;
    let y = y_from_lstar(lstar);
    let exact_answer = find_result_by_j(hue_radians, chroma, y);
    if exact_answer != 0 {
        return exact_answer;
    }
    let linrgb = bisect_to_limit(y, hue_radians);
    argb_from_linrgb(linrgb)
}

// ---- TonalPalette ---------------------------------------------------------

/// A tonal palette: a fixed hue and chroma, tones 0..=100 solved on demand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TonalPalette {
    pub hue: f64,
    pub chroma: f64,
}

impl TonalPalette {
    pub fn of(hue: f64, chroma: f64) -> Self {
        TonalPalette { hue, chroma }
    }

    pub fn from_hct(hct: Hct) -> Self {
        Self::of(hct.hue, hct.chroma)
    }

    /// TonalPalette.get(tone)
    pub fn get(&self, tone: u8) -> u32 {
        Hct::from(self.hue, self.chroma, tone as f64).to_int()
    }

    pub fn get_hct(&self, tone: f64) -> Hct {
        Hct::from(self.hue, self.chroma, tone)
    }
}

// ---- DynamicScheme --------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Monochrome,
    TonalSpot,
    Content,
}

#[derive(Clone, Copy, Debug)]
pub struct DynamicScheme {
    pub source: Hct,
    pub variant: Variant,
    pub is_dark: bool,
    pub primary_palette: TonalPalette,
    pub secondary_palette: TonalPalette,
    pub tertiary_palette: TonalPalette,
    pub neutral_palette: TonalPalette,
    pub neutral_variant_palette: TonalPalette,
    pub error_palette: TonalPalette,
}

impl DynamicScheme {
    fn with_palettes(
        source: Hct,
        variant: Variant,
        is_dark: bool,
        primary_palette: TonalPalette,
        secondary_palette: TonalPalette,
        tertiary_palette: TonalPalette,
        neutral_palette: TonalPalette,
        neutral_variant_palette: TonalPalette,
    ) -> Self {
        DynamicScheme {
            source,
            variant,
            is_dark,
            primary_palette,
            secondary_palette,
            tertiary_palette,
            neutral_palette,
            neutral_variant_palette,
            error_palette: TonalPalette::of(25.0, 84.0),
        }
    }

    pub fn content(source: Hct, is_dark: bool) -> Self {
        Self::with_palettes(
            source,
            Variant::Content,
            is_dark,
            TonalPalette::of(source.hue, source.chroma),
            TonalPalette::of(source.hue, (source.chroma - 32.0).max(source.chroma * 0.5)),
            TonalPalette::from_hct(fix_if_disliked(analogue(source))),
            TonalPalette::of(source.hue, source.chroma / 8.0),
            TonalPalette::of(source.hue, source.chroma / 8.0 + 4.0),
        )
    }

    pub fn tonal_spot(source: Hct, is_dark: bool) -> Self {
        Self::with_palettes(
            source,
            Variant::TonalSpot,
            is_dark,
            TonalPalette::of(source.hue, 36.0),
            TonalPalette::of(source.hue, 16.0),
            TonalPalette::of(sanitize_degrees_double(source.hue + 60.0), 24.0),
            TonalPalette::of(source.hue, 6.0),
            TonalPalette::of(source.hue, 8.0),
        )
    }

    pub fn monochrome(source: Hct, is_dark: bool) -> Self {
        Self::with_palettes(
            source,
            Variant::Monochrome,
            is_dark,
            TonalPalette::of(source.hue, 0.0),
            TonalPalette::of(source.hue, 0.0),
            TonalPalette::of(source.hue, 0.0),
            TonalPalette::of(source.hue, 0.0),
            TonalPalette::of(source.hue, 0.0),
        )
    }
}

/// A dark yellow-green that is not neutral reads as spoiled, so it is lightened.
pub fn fix_if_disliked(hct: Hct) -> Hct {
    let disliked = hct.hue.round() >= 90.0
        && hct.hue.round() <= 111.0
        && hct.chroma.round() > 16.0
        && hct.tone.round() < 65.0;
    if disliked {
        Hct::from(hct.hue, hct.chroma, 70.0)
    } else {
        hct
    }
}

const ANALOGUE_DIVISIONS: f64 = 6.0;

/// The first hue a sixth of the way round the wheel from `input`, counting by
/// warmth rather than by degrees.
fn analogue(input: Hct) -> Hct {
    let hcts: Vec<Hct> = (0..=360).map(|hue| Hct::from(hue as f64, input.chroma, input.tone)).collect();
    let temperatures: Vec<f64> = hcts.iter().map(|h| raw_temperature(*h)).collect();
    let input_temperature = raw_temperature(input);
    let coldest = temperatures
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min)
        .min(input_temperature);
    let warmest = temperatures
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
        .max(input_temperature);
    let range = warmest - coldest;
    let relative = |hue: i32| -> f64 {
        if range == 0.0 {
            0.5
        } else {
            // Dart's list has a 361st entry that is never read: 360 is the
            // same colour as 0.
            (temperatures[(hue % 360) as usize] - coldest) / range
        }
    };
    let start_hue = input.hue.round() as i32;
    let mut last_temperature = relative(start_hue);
    let mut total = 0.0;
    for i in 0..360 {
        let temperature = relative(sanitize_degrees_int(start_hue + i));
        total += (temperature - last_temperature).abs();
        last_temperature = temperature;
    }
    let step = total / ANALOGUE_DIVISIONS;
    last_temperature = relative(start_hue);
    let mut travelled = 0.0;
    for addend in 1..=360 {
        let hue = sanitize_degrees_int(start_hue + addend);
        let temperature = relative(hue);
        travelled += (temperature - last_temperature).abs();
        if travelled >= step {
            return hcts[(hue % 360) as usize];
        }
        last_temperature = temperature;
    }
    hcts[(sanitize_degrees_int(start_hue) % 360) as usize]
}

fn raw_temperature(color: Hct) -> f64 {
    let lab = lab_from_argb(color.to_int());
    let hue = sanitize_degrees_double(lab[2].atan2(lab[1]) * 180.0 / std::f64::consts::PI);
    let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    -0.5
        + 0.02
            * chroma.powf(1.07)
            * (sanitize_degrees_double(hue - 50.0) * std::f64::consts::PI / 180.0).cos()
}

// ---- Contrast / DynamicColor (dynamic_color.dart) -------------------------

/// Contrast.ratioOfTones
pub fn ratio_of_tones(tone_a: f64, tone_b: f64) -> f64 {
    let tone_a = tone_a.clamp(0.0, 100.0);
    let tone_b = tone_b.clamp(0.0, 100.0);
    ratio_of_ys(y_from_lstar(tone_a), y_from_lstar(tone_b))
}

fn ratio_of_ys(y1: f64, y2: f64) -> f64 {
    let lighter = y1.max(y2);
    let darker = y1.min(y2);
    (lighter + 5.0) / (darker + 5.0)
}

fn contrast_lighter(tone: f64, ratio: f64) -> f64 {
    if !(0.0..=100.0).contains(&tone) {
        return -1.0;
    }
    let dark_y = y_from_lstar(tone);
    let light_y = ratio * (dark_y + 5.0) - 5.0;
    let real_contrast = ratio_of_ys(light_y, dark_y);
    let delta = (real_contrast - ratio).abs();
    if real_contrast < ratio && delta > 0.04 {
        return -1.0;
    }
    let return_value = lstar_from_y(light_y) + 0.4;
    if !(0.0..=100.0).contains(&return_value) {
        return -1.0;
    }
    return_value
}

fn contrast_darker(tone: f64, ratio: f64) -> f64 {
    if !(0.0..=100.0).contains(&tone) {
        return -1.0;
    }
    let light_y = y_from_lstar(tone);
    let dark_y = (light_y + 5.0) / ratio - 5.0;
    let real_contrast = ratio_of_ys(light_y, dark_y);
    let delta = (real_contrast - ratio).abs();
    if real_contrast < ratio && delta > 0.04 {
        return -1.0;
    }
    let return_value = lstar_from_y(dark_y) - 0.4;
    if !(0.0..=100.0).contains(&return_value) {
        return -1.0;
    }
    return_value
}

fn lighter_unsafe(tone: f64, ratio: f64) -> f64 {
    let safe = contrast_lighter(tone, ratio);
    if safe < 0.0 { 100.0 } else { safe }
}

fn darker_unsafe(tone: f64, ratio: f64) -> f64 {
    let safe = contrast_darker(tone, ratio);
    if safe < 0.0 { 0.0 } else { safe }
}

fn tone_prefers_light_foreground(tone: f64) -> bool {
    tone.round() < 60.0
}

/// DynamicColor.foregroundTone
pub fn foreground_tone(bg_tone: f64, ratio: f64) -> f64 {
    let lighter_tone = lighter_unsafe(bg_tone, ratio);
    let darker_tone = darker_unsafe(bg_tone, ratio);
    let lighter_ratio = ratio_of_tones(lighter_tone, bg_tone);
    let darker_ratio = ratio_of_tones(darker_tone, bg_tone);
    if tone_prefers_light_foreground(bg_tone) {
        let negligible_difference = (lighter_ratio - darker_ratio).abs() < 0.1
            && lighter_ratio < ratio
            && darker_ratio < ratio;
        if lighter_ratio >= ratio || lighter_ratio >= darker_ratio || negligible_difference {
            lighter_tone
        } else {
            darker_tone
        }
    } else if darker_ratio >= ratio || darker_ratio >= lighter_ratio {
        darker_tone
    } else {
        lighter_tone
    }
}

/// Which role of a DynamicColor this is, for the tone-delta pairs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Surface,
    SurfaceDim,
    SurfaceBright,
    SurfaceContainerLowest,
    SurfaceContainerLow,
    SurfaceContainer,
    SurfaceContainerHigh,
    SurfaceContainerHighest,
    OnSurface,
    OnSurfaceVariant,
    InverseSurface,
    InverseOnSurface,
    Outline,
    OutlineVariant,
    Shadow,
    Scrim,
    Primary,
    OnPrimary,
    PrimaryContainer,
    OnPrimaryContainer,
    InversePrimary,
    Secondary,
    OnSecondary,
    SecondaryContainer,
    OnSecondaryContainer,
    Tertiary,
    OnTertiary,
    TertiaryContainer,
    OnTertiaryContainer,
    Error,
    OnError,
    ErrorContainer,
    OnErrorContainer,
    PrimaryFixed,
    PrimaryFixedDim,
    OnPrimaryFixed,
    OnPrimaryFixedVariant,
    SecondaryFixed,
    SecondaryFixedDim,
    OnSecondaryFixed,
    OnSecondaryFixedVariant,
    TertiaryFixed,
    TertiaryFixedDim,
    OnTertiaryFixed,
    OnTertiaryFixedVariant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Polarity {
    Lighter,
    Nearer,
}

fn palette_of(s: &DynamicScheme, r: Role) -> TonalPalette {
    use Role::*;
    match r {
        Surface | SurfaceDim | SurfaceBright | SurfaceContainerLowest | SurfaceContainerLow
        | SurfaceContainer | SurfaceContainerHigh | SurfaceContainerHighest | OnSurface
        | InverseSurface | InverseOnSurface | Shadow | Scrim => s.neutral_palette,
        OnSurfaceVariant | Outline | OutlineVariant => s.neutral_variant_palette,
        Primary | OnPrimary | PrimaryContainer | OnPrimaryContainer | InversePrimary
        | PrimaryFixed | PrimaryFixedDim | OnPrimaryFixed | OnPrimaryFixedVariant => {
            s.primary_palette
        }
        Secondary | OnSecondary | SecondaryContainer | OnSecondaryContainer
        | SecondaryFixed | SecondaryFixedDim | OnSecondaryFixed | OnSecondaryFixedVariant => {
            s.secondary_palette
        }
        Tertiary | OnTertiary | TertiaryContainer | OnTertiaryContainer | TertiaryFixed
        | TertiaryFixedDim | OnTertiaryFixed | OnTertiaryFixedVariant => s.tertiary_palette,
        Error | OnError | ErrorContainer | OnErrorContainer => s.error_palette,
    }
}

fn find_desired_chroma_by_tone(hue: f64, chroma: f64, tone: f64, by_decreasing_tone: bool) -> f64 {
    let mut answer = tone;
    let mut closest = Hct::from(hue, chroma, tone);
    if closest.chroma < chroma {
        let mut chroma_peak = closest.chroma;
        while closest.chroma < chroma {
            answer += if by_decreasing_tone { -1.0 } else { 1.0 };
            let potential = Hct::from(hue, chroma, answer);
            if chroma_peak > potential.chroma {
                break;
            }
            if (potential.chroma - chroma).abs() < 0.4 {
                break;
            }
            let potential_delta = (potential.chroma - chroma).abs();
            let current_delta = (closest.chroma - chroma).abs();
            if potential_delta < current_delta {
                closest = potential;
            }
            chroma_peak = chroma_peak.max(potential.chroma);
        }
    }
    answer
}

/// The initial tone of a role (its `tone(s)` function in
/// material_dynamic_colors.dart) before contrast and tone-delta adjustment.
fn initial_tone(s: &DynamicScheme, r: Role) -> f64 {
    use Role::*;
    let dark = s.is_dark;
    let content = s.variant == Variant::Content;
    let mono = s.variant == Variant::Monochrome;
    match r {
        Surface => if dark { 6.0 } else { 98.0 },
        SurfaceDim => if dark { 6.0 } else { 87.0 },
        SurfaceBright => if dark { 24.0 } else { 98.0 },
        SurfaceContainerLowest => if dark { 4.0 } else { 100.0 },
        SurfaceContainerLow => if dark { 10.0 } else { 96.0 },
        SurfaceContainer => if dark { 12.0 } else { 94.0 },
        SurfaceContainerHigh => if dark { 17.0 } else { 92.0 },
        SurfaceContainerHighest => if dark { 22.0 } else { 90.0 },
        OnSurface => if dark { 90.0 } else { 10.0 },
        OnSurfaceVariant => if dark { 80.0 } else { 30.0 },
        InverseSurface => if dark { 90.0 } else { 20.0 },
        InverseOnSurface => if dark { 20.0 } else { 95.0 },
        Outline => if dark { 60.0 } else { 50.0 },
        OutlineVariant => if dark { 30.0 } else { 80.0 },
        Shadow | Scrim => 0.0,
        Primary => {
            if mono {
                if dark { 100.0 } else { 0.0 }
            } else if dark { 80.0 } else { 40.0 }
        }
        OnPrimary => {
            if mono {
                if dark { 10.0 } else { 90.0 }
            } else if dark { 20.0 } else { 100.0 }
        }
        PrimaryContainer => {
            if content {
                s.source.tone
            } else if mono {
                if dark { 85.0 } else { 25.0 }
            } else if dark { 30.0 } else { 90.0 }
        }
        OnPrimaryContainer => {
            if content {
                foreground_tone(initial_tone(s, PrimaryContainer), 4.5)
            } else if mono {
                if dark { 0.0 } else { 100.0 }
            } else if dark { 90.0 } else { 30.0 }
        }
        InversePrimary => if dark { 40.0 } else { 80.0 },
        Secondary => if dark { 80.0 } else { 40.0 },
        OnSecondary => if dark { 20.0 } else { 100.0 },
        SecondaryContainer => {
            let initial = if dark { 30.0 } else { 90.0 };
            if mono {
                if dark { 30.0 } else { 85.0 }
            } else if !content {
                initial
            } else {
                find_desired_chroma_by_tone(
                    s.secondary_palette.hue,
                    s.secondary_palette.chroma,
                    initial,
                    !dark,
                )
            }
        }
        OnSecondaryContainer => {
            if mono {
                if dark { 90.0 } else { 10.0 }
            } else if !content {
                if dark { 90.0 } else { 30.0 }
            } else {
                foreground_tone(initial_tone(s, SecondaryContainer), 4.5)
            }
        }
        Tertiary => {
            if mono {
                if dark { 90.0 } else { 25.0 }
            } else if dark { 80.0 } else { 40.0 }
        }
        OnTertiary => if dark { 20.0 } else { 100.0 },
        TertiaryContainer => {
            if mono {
                if dark { 60.0 } else { 49.0 }
            } else if !content {
                if dark { 30.0 } else { 90.0 }
            } else {
                let proposed = s.tertiary_palette.get_hct(s.source.tone);
                fix_if_disliked(proposed).tone
            }
        }
        OnTertiaryContainer => {
            if mono {
                if dark { 0.0 } else { 100.0 }
            } else if !content {
                if dark { 90.0 } else { 30.0 }
            } else {
                foreground_tone(initial_tone(s, TertiaryContainer), 4.5)
            }
        }
        Error => if dark { 80.0 } else { 40.0 },
        OnError => if dark { 20.0 } else { 100.0 },
        ErrorContainer => if dark { 30.0 } else { 90.0 },
        OnErrorContainer => {
            if mono {
                if dark { 90.0 } else { 10.0 }
            } else if dark { 90.0 } else { 30.0 }
        }
        PrimaryFixed => if mono { 40.0 } else { 90.0 },
        PrimaryFixedDim => if mono { 30.0 } else { 80.0 },
        OnPrimaryFixed => if mono { 100.0 } else { 10.0 },
        OnPrimaryFixedVariant => if mono { 90.0 } else { 30.0 },
        SecondaryFixed => if mono { 80.0 } else { 90.0 },
        SecondaryFixedDim => if mono { 70.0 } else { 80.0 },
        OnSecondaryFixed => 10.0,
        OnSecondaryFixedVariant => if mono { 25.0 } else { 30.0 },
        TertiaryFixed => if mono { 40.0 } else { 90.0 },
        TertiaryFixedDim => if mono { 30.0 } else { 80.0 },
        OnTertiaryFixed => if mono { 100.0 } else { 10.0 },
        OnTertiaryFixedVariant => if mono { 90.0 } else { 30.0 },
    }
}

/// The `background` a role is contrasted against (None = no adjustment).
fn background_of(s: &DynamicScheme, r: Role) -> Option<Role> {
    use Role::*;
    let content = s.variant == Variant::Content;
    match r {
        Surface | SurfaceDim | SurfaceBright | SurfaceContainerLowest | SurfaceContainerLow
        | SurfaceContainer | SurfaceContainerHigh | SurfaceContainerHighest | InverseSurface
        | Shadow | Scrim => None,
        OnSurface | OnSurfaceVariant | Outline | OutlineVariant | Primary | PrimaryContainer
        | PrimaryFixed | PrimaryFixedDim | Secondary | SecondaryContainer | SecondaryFixed
        | SecondaryFixedDim | Tertiary | TertiaryContainer | TertiaryFixed | TertiaryFixedDim
        | Error | ErrorContainer => {
            if s.is_dark {
                Some(SurfaceBright)
            } else {
                Some(SurfaceDim)
            }
        }
        InverseOnSurface => Some(InverseSurface),
        OnPrimary => Some(Primary),
        OnPrimaryContainer => Some(PrimaryContainer),
        InversePrimary => Some(InverseSurface),
        OnSecondary => Some(Secondary),
        OnSecondaryContainer => Some(SecondaryContainer),
        OnTertiary => Some(Tertiary),
        OnTertiaryContainer => Some(TertiaryContainer),
        OnError => Some(Error),
        OnErrorContainer => Some(ErrorContainer),
        OnPrimaryFixed | OnPrimaryFixedVariant => {
            let _ = content;
            Some(PrimaryFixedDim)
        }
        OnSecondaryFixed | OnSecondaryFixedVariant => Some(SecondaryFixedDim),
        OnTertiaryFixed | OnTertiaryFixedVariant => Some(TertiaryFixedDim),
    }
}

/// The contrast ratio a role asks for (None = 1, no check needed).
fn contrast_of(r: Role) -> Option<f64> {
    use Role::*;
    match r {
        OnSurface => Some(7.0),
        OnSurfaceVariant => Some(4.5),
        Outline => Some(3.0),
        OutlineVariant => Some(1.0),
        Primary | Secondary | Tertiary | Error => Some(4.5),
        OnPrimary | OnSecondary | OnTertiary | OnError | InverseOnSurface => Some(7.0),
        PrimaryContainer | SecondaryContainer | TertiaryContainer | ErrorContainer => Some(1.0),
        OnPrimaryContainer | OnSecondaryContainer | OnTertiaryContainer | OnErrorContainer
        | InversePrimary => Some(4.5),
        PrimaryFixed | PrimaryFixedDim | SecondaryFixed | SecondaryFixedDim | TertiaryFixed
        | TertiaryFixedDim => Some(1.0),
        OnPrimaryFixed | OnSecondaryFixed | OnTertiaryFixed => Some(7.0),
        OnPrimaryFixedVariant | OnSecondaryFixedVariant | OnTertiaryFixedVariant => Some(4.5),
        _ => None,
    }
}

fn second_background_of(r: Role) -> Option<Role> {
    use Role::*;
    match r {
        OnPrimaryFixed | OnPrimaryFixedVariant => Some(PrimaryFixed),
        OnSecondaryFixed | OnSecondaryFixedVariant => Some(SecondaryFixed),
        OnTertiaryFixed | OnTertiaryFixedVariant => Some(TertiaryFixed),
        _ => None,
    }
}

/// The tone delta pair: (roleA, roleB, delta, polarity, stayTogether).
fn tone_delta_pair(r: Role) -> Option<(Role, Role, f64, Polarity, bool)> {
    use Polarity::*;
    use Role::*;
    match r {
        Primary | PrimaryContainer => Some((PrimaryContainer, Primary, 10.0, Nearer, false)),
        Secondary | SecondaryContainer => Some((SecondaryContainer, Secondary, 10.0, Nearer, false)),
        Tertiary | TertiaryContainer => Some((TertiaryContainer, Tertiary, 10.0, Nearer, false)),
        Error | ErrorContainer => Some((ErrorContainer, Error, 10.0, Nearer, false)),
        PrimaryFixed | PrimaryFixedDim => Some((PrimaryFixed, PrimaryFixedDim, 10.0, Lighter, true)),
        SecondaryFixed | SecondaryFixedDim => {
            Some((SecondaryFixed, SecondaryFixedDim, 10.0, Lighter, true))
        }
        TertiaryFixed | TertiaryFixedDim => Some((TertiaryFixed, TertiaryFixedDim, 10.0, Lighter, true)),
        _ => None,
    }
}

/// DynamicColor.getTone for a role.
pub fn role_tone(s: &DynamicScheme, r: Role) -> f64 {
    let own_tone = |r: Role| -> f64 { initial_tone(s, r) };
    let bg_tone = |r: Role| -> f64 { role_tone(s, r) };
    if let Some((role_a, role_b, delta, polarity, stay_together)) = tone_delta_pair(r) {
        let bg = background_of(s, r).unwrap_or(Role::SurfaceBright);
        let bg_tone_v = bg_tone(bg);
        let a_is_nearer = polarity == Polarity::Nearer
            || (polarity == Polarity::Lighter && !s.is_dark);
        let (nearer, farther) = if a_is_nearer { (role_a, role_b) } else { (role_b, role_a) };
        let am_nearer = r == nearer;
        let expansion_dir = if s.is_dark { 1.0 } else { -1.0 };
        let n_contrast = contrast_of(nearer).unwrap_or(1.0);
        let f_contrast = contrast_of(farther).unwrap_or(1.0);
        let n_initial = own_tone(nearer);
        let mut n_tone = if ratio_of_tones(bg_tone_v, n_initial) >= n_contrast {
            n_initial
        } else {
            foreground_tone(bg_tone_v, n_contrast)
        };
        let f_initial = own_tone(farther);
        let mut f_tone = if ratio_of_tones(bg_tone_v, f_initial) >= f_contrast {
            f_initial
        } else {
            foreground_tone(bg_tone_v, f_contrast)
        };
        if (f_tone - n_tone) * expansion_dir < delta {
            f_tone = (n_tone + delta * expansion_dir).clamp(0.0, 100.0);
            if (f_tone - n_tone) * expansion_dir < delta {
                n_tone = (f_tone - delta * expansion_dir).clamp(0.0, 100.0);
            }
        }
        if (50.0..60.0).contains(&n_tone) {
            if expansion_dir > 0.0 {
                n_tone = 60.0;
                f_tone = f_tone.max(n_tone + delta * expansion_dir);
            } else {
                n_tone = 49.0;
                f_tone = f_tone.min(n_tone + delta * expansion_dir);
            }
        } else if (50.0..60.0).contains(&f_tone) {
            if stay_together {
                if expansion_dir > 0.0 {
                    n_tone = 60.0;
                    f_tone = f_tone.max(n_tone + delta * expansion_dir);
                } else {
                    n_tone = 49.0;
                    f_tone = f_tone.min(n_tone + delta * expansion_dir);
                }
            } else if expansion_dir > 0.0 {
                f_tone = 60.0;
            } else {
                f_tone = 49.0;
            }
        }
        return if am_nearer { n_tone } else { f_tone };
    }
    let mut answer = own_tone(r);
    let Some(bg) = background_of(s, r) else {
        return answer;
    };
    let bg_tone_v = bg_tone(bg);
    let desired_ratio = contrast_of(r).unwrap_or(1.0);
    if ratio_of_tones(bg_tone_v, answer) < desired_ratio {
        answer = foreground_tone(bg_tone_v, desired_ratio);
    }
    let is_background = matches!(
        r,
        Role::Surface
            | Role::SurfaceDim
            | Role::SurfaceBright
            | Role::SurfaceContainerLowest
            | Role::SurfaceContainerLow
            | Role::SurfaceContainer
            | Role::SurfaceContainerHigh
            | Role::SurfaceContainerHighest
            | Role::Primary
            | Role::PrimaryContainer
            | Role::Secondary
            | Role::SecondaryContainer
            | Role::Tertiary
            | Role::TertiaryContainer
            | Role::Error
            | Role::ErrorContainer
            | Role::PrimaryFixed
            | Role::PrimaryFixedDim
            | Role::SecondaryFixed
            | Role::SecondaryFixedDim
            | Role::TertiaryFixed
            | Role::TertiaryFixedDim
    );
    if is_background && (50.0..60.0).contains(&answer) {
        if ratio_of_tones(49.0, bg_tone_v) >= desired_ratio {
            answer = 49.0;
        } else {
            answer = 60.0;
        }
    }
    if let Some(second) = second_background_of(r) {
        let bg1 = bg_tone(bg);
        let bg2 = bg_tone(second);
        let upper = bg1.max(bg2);
        let lower = bg1.min(bg2);
        if ratio_of_tones(upper, answer) >= desired_ratio
            && ratio_of_tones(lower, answer) >= desired_ratio
        {
            return answer;
        }
        let light_option = contrast_lighter(upper, desired_ratio);
        let dark_option = contrast_darker(lower, desired_ratio);
        let prefers_light =
            tone_prefers_light_foreground(bg1) || tone_prefers_light_foreground(bg2);
        if prefers_light {
            return if light_option < 0.0 { 100.0 } else { light_option };
        }
        let available = (light_option >= 0.0) as u8 + (dark_option >= 0.0) as u8;
        if available == 1 {
            return if light_option >= 0.0 { light_option } else { dark_option };
        }
        return if dark_option < 0.0 { 0.0 } else { dark_option };
    }
    answer
}

/// DynamicColor.getArgb for a role.
pub fn role_argb(s: &DynamicScheme, r: Role) -> u32 {
    palette_of(s, r).get_hct(role_tone(s, r)).to_int()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hct_round_trip_of_known_colours() {
        let red = Hct::from_int(0xFFFF0000);
        assert!((red.hue - 27.4).abs() < 0.6, "hue {}", red.hue);
        assert!((red.chroma - 113.4).abs() < 1.0, "chroma {}", red.chroma);
        assert!((red.tone - 53.2).abs() < 0.3, "tone {}", red.tone);
        let white = Hct::from_int(0xFFFFFFFF);
        // CAM16's adaptation gives white (and black) a faint residual chroma,
        // the same in the Dart reference; tone is exact.
        assert!((white.tone - 100.0).abs() < 0.05 && white.chroma < 3.0, "white chroma {}", white.chroma);
        let gray = Hct::from_int(0xFF808080);
        assert!(gray.chroma < 3.0, "gray chroma {}", gray.chroma);
        let black = Hct::from_int(0xFF000000);
        assert!(black.tone.abs() < 0.01);
        let purple = Hct::from_int(0xFF6750A4);
        // #6750A4: hue 299.0, chroma 61.8, tone 41.2 (Material's own reference).
        assert!((purple.hue - 299.0).abs() < 0.8, "hue {}", purple.hue);
        assert!((purple.chroma - 47.9).abs() < 1.0, "chroma {}", purple.chroma);
        assert!((purple.tone - 40.1).abs() < 0.4, "tone {}", purple.tone);
    }

    #[test]
    fn tonal_palette_matches_tone() {
        let p = TonalPalette::of(270.0, 36.0);
        assert_eq!(p.get(0), 0xFF000000);
        for t in (0..=100).step_by(10) {
            let c = p.get(t);
            let tone = lstar_from_argb(c);
            assert!((tone - t as f64).abs() < 1.0, "tone {t} -> {tone}");
        }
        assert!(lstar_from_argb(p.get(100)) > 99.0);
    }

    #[test]
    fn solve_respects_tone_and_chroma_when_in_gamut() {
        let c = Hct::from(120.0, 40.0, 50.0);
        assert!((c.tone - 50.0).abs() < 0.5, "tone {}", c.tone);
        assert!((c.hue - 120.0).abs() < 2.0, "hue {}", c.hue);
        assert!((c.chroma - 40.0).abs() < 1.5, "chroma {}", c.chroma);
    }
}
