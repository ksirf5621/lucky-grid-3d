//! Procedural mesh: a sharp-edged box slab used for both tiles and the board.

use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl Vertex {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
    };
}

pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// A unit box: footprint 1 x 1 in the XZ plane (x, z in -0.5..0.5), height 1
/// along +Y (y in 0..1), with sharp corners and flat faces. The top-face `uv`
/// is the local xz footprint remapped to 0..1, which lets the tile shader
/// sample its number cell upright.
pub fn slab() -> MeshData {
    let mut vertices: Vec<Vertex> = Vec::with_capacity(20);
    let mut indices: Vec<u32> = Vec::with_capacity(36);

    // Each face: 4 corners in counter-clockwise order seen from outside.
    let mut quad = |corners: [[f32; 3]; 4], normal: [f32; 3], uvs: [[f32; 2]; 4]| {
        let base = vertices.len() as u32;
        for i in 0..4 {
            vertices.push(Vertex { pos: corners[i], normal, uv: uvs[i] });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    // Top (+Y). The camera looks toward -Z, so +X is the viewer's right and
    // the far edge (z = -0.5) is the top of the glyph: uv = (x + 0.5, 0.5 - z).
    // (Sampling (x + 0.5, z + 0.5) read the number upside-down.)
    quad(
        [
            [-0.5, 1.0, -0.5],
            [-0.5, 1.0, 0.5],
            [0.5, 1.0, 0.5],
            [0.5, 1.0, -0.5],
        ],
        [0.0, 1.0, 0.0],
        [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
    );
    // Front (+Z)
    quad(
        [
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
            [0.5, 1.0, 0.5],
            [-0.5, 1.0, 0.5],
        ],
        [0.0, 0.0, 1.0],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    // Right (+X)
    quad(
        [
            [0.5, 0.0, 0.5],
            [0.5, 0.0, -0.5],
            [0.5, 1.0, -0.5],
            [0.5, 1.0, 0.5],
        ],
        [1.0, 0.0, 0.0],
        [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
    );
    // Back (-Z)
    quad(
        [
            [0.5, 0.0, -0.5],
            [-0.5, 0.0, -0.5],
            [-0.5, 1.0, -0.5],
            [0.5, 1.0, -0.5],
        ],
        [0.0, 0.0, -1.0],
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    // Left (-X)
    quad(
        [
            [-0.5, 0.0, -0.5],
            [-0.5, 0.0, 0.5],
            [-0.5, 1.0, 0.5],
            [-0.5, 1.0, -0.5],
        ],
        [-1.0, 0.0, 0.0],
        [[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
    );

    MeshData { vertices, indices }
}

/// Radial segments of the wheel's outer wall (also the sector edge count).
pub const WHEEL_SEGMENTS: usize = 64;

/// A spinning wheel: a round plinth with a bevel. The top face lies at
/// y = 0 (the wheel top), the bevel and the wall go down by `H` where
/// `H = -1.0` is the `.unit_y` scale. `uv` on the top face is the disc's
/// own coordinates remapped to 0..1: `u = (x + R) / 2R`, `v = (z + R) / 2R`
/// (the fragment shader uses it as the face's local position for the sector
/// pattern, so the host rotates the geometry and shifts/rotates the uv
/// lookup with the wheel instead). The walls carry `uv.x` around the rim
/// (0..1) and `uv.y` 0 at the top edge, 1 at the base.
pub fn wheel() -> MeshData {
    const SEG: usize = WHEEL_SEGMENTS;
    let mut vertices: Vec<Vertex> = Vec::with_capacity(SEG * 6 + 2);
    let mut indices: Vec<u32> = Vec::with_capacity(SEG * 12 + 12);

    // ---- top face (fan around the centre), normal +Y
    let center = vertices.len() as u32;
    vertices.push(Vertex { pos: [0.0, 0.0, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5] });
    let ring0 = vertices.len() as u32;
    for i in 0..SEG {
        let a = i as f32 / SEG as f32 * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        vertices.push(Vertex { pos: [ca, 0.0, sa], normal: [0.0, 1.0, 0.0], uv: [(ca + 1.0) * 0.5, (sa + 1.0) * 0.5] });
    }
    for i in 0..SEG {
        let j = (i + 1) % SEG;
        indices.extend_from_slice(&[center, ring0 + i as u32, ring0 + j as u32]);
    }

    // ---- outer wall: from the top rim down the bevel, with the face normal
    // blended from up (top edge) to outward (mid bevel) to flat (base)
    let rows: [(f32, [f32; 3], [f32; 2]); 3] = [
        (0.0, [0.0, 0.88, 0.47], [1.0, 0.0]),
        (-0.52, [0.0, 0.50, 0.87], [1.0, 0.5]),
        (-1.0, [0.0, 0.05, 1.0], [1.0, 1.0]),
    ];
    let wall0 = vertices.len() as u32;
    for i in 0..=SEG {
        let a = i as f32 / SEG as f32 * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        for (y, n, t) in rows {
            // the face turns from the top rim (leaning outward) to a flat wall
            vertices.push(Vertex {
                pos: [ca * n[2], y, sa * n[2]],
                normal: [ca * n[2], n[1], sa * n[2]],
                uv: [i as f32 / SEG as f32, t[1]],
            });
        }
    }
    for i in 0..SEG {
        for r in 0..2usize {
            let a = wall0 + (i * 3 + r) as u32;
            let b = wall0 + ((i + 1) * 3 + r) as u32;
            // two triangles per quad, counter-clockwise seen from outside
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    MeshData { vertices, indices }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the top face the digit atlas samples uv = (x + 0.5, 0.5 - z). The
    /// camera views the board from +Z looking toward -Z, so on screen the
    /// glyph's top (uv.y = 0, the far z = -0.5 edge) must sit above and its
    /// left (uv.x = 0, x = -0.5) to the left: the number reads upright.
    #[test]
    fn top_face_uv_puts_the_glyph_upright_for_the_board_camera() {
        let mesh = slab();
        let top: Vec<&Vertex> = mesh.vertices.iter().filter(|v| v.normal[1] > 0.5).collect();
        assert_eq!(top.len(), 4, "a top quad");
        // screen space as seen by a camera on +Z with +Y up: right = +x, up = -z
        for v in &top {
            let (x, z) = (v.pos[0], v.pos[2]);
            let expected_u = x + 0.5;
            let expected_v = 0.5 - z;
            assert!((v.uv[0] - expected_u).abs() < 1e-6, "u follows +X: {v:?}");
            assert!((v.uv[1] - expected_v).abs() < 1e-6, "v decreases toward the viewer: {v:?}");
        }
        let mut got: Vec<([f32; 2], [f32; 2])> = top.iter().map(|v| ([v.pos[0], v.pos[2]], v.uv)).collect();
        let mut want: Vec<([f32; 2], [f32; 2])> = top
            .iter()
            .map(|v| ([v.pos[0], v.pos[2]], [v.pos[0] + 0.5, 0.5 - v.pos[2]]))
            .collect();
        got.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        want.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (g, w) in got.iter().zip(want.iter()) {
            assert!((g.1[0] - w.1[0]).abs() < 1e-6 && (g.1[1] - w.1[1]).abs() < 1e-6, "corner {:?} carries {:?}, expected {:?}", g.0, g.1, w.1);
        }
    }
}
