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
        for (pos, uv) in corners.into_iter().zip(uvs) {
            vertices.push(Vertex { pos, normal, uv });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    // Top (+Y). uv = (x + 0.5, z + 0.5): the back edge is the top of the glyph.
    quad(
        [
            [-0.5, 1.0, -0.5],
            [-0.5, 1.0, 0.5],
            [0.5, 1.0, 0.5],
            [0.5, 1.0, -0.5],
        ],
        [0.0, 1.0, 0.0],
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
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
