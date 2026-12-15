use std::{
    mem::{size_of, size_of_val},
    slice,
};
use tiny_skia::Pixmap;
use windows::{
    core::{s, Result, PCSTR},
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{Fxc::D3DCompile, *},
            Direct3D11::*,
            Dxgi::Common::*,
        },
    },
};

pub const WIDTH: u32 = 784;
pub const HEIGHT: u32 = 672;
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 4],
    pub normal: [f32; 4],
    pub detail: [f32; 4],
}

pub struct Renderer {
    context: ID3D11DeviceContext,
    motion: ID3D11Buffer,
    field: Option<(ID3D11Buffer, usize)>,
    background: Option<(ID3D11Texture2D, (u32, u32))>,
    color: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
    depth: ID3D11DepthStencilView,
    resolved: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    blend: ID3D11BlendState,
    read_depth: ID3D11DepthStencilState,
    translucent_start: u32,
    count: u32,
}

fn shader(source: &[u8], entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let mut code = None;
    let mut log = None;
    unsafe {
        let result = D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut code,
            Some(&mut log),
        );
        if let Some(log) = log {
            let text = slice::from_raw_parts(log.GetBufferPointer().cast(), log.GetBufferSize());
            eprintln!("{}", String::from_utf8_lossy(text));
        }
        result?;
        let code = code.unwrap();
        Ok(slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize()).to_vec())
    }
}

fn buffer<T: Copy>(
    device: &ID3D11Device,
    data: &[T],
    kind: D3D11_BIND_FLAG,
) -> Result<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: size_of_val(data) as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: kind.0 as u32,
        ..Default::default()
    };
    let initial = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr().cast(),
        ..Default::default()
    };
    let mut buffer = None;
    unsafe {
        device.CreateBuffer(&desc, Some(&initial), Some(&mut buffer))?;
    }
    Ok(buffer.unwrap())
}

fn texture(
    device: &ID3D11Device,
    format: DXGI_FORMAT,
    samples: u32,
    bind: D3D11_BIND_FLAG,
    read: bool,
) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: WIDTH,
        Height: HEIGHT,
        ArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: samples,
            Quality: 0,
        },
        BindFlags: bind.0 as u32,
        Usage: if read {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        CPUAccessFlags: if read {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        ..Default::default()
    };
    let mut texture = None;
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
    }
    Ok(texture.unwrap())
}

impl Renderer {
    pub fn new(
        vertices: &[Vertex],
        indices: &[u32],
        translucent_start: u32,
        source: &[u8],
    ) -> Result<Self> {
        let count = indices.len() as u32;
        assert!(translucent_start <= count);
        // Private offscreen context. Input and the rest of the desktop overlay
        // continue to use Win32, independent of the selected 3D adapter.
        let mut device = None;
        let mut context = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.unwrap();
        let context = context.unwrap();
        let color = texture(&device, FORMAT, 4, D3D11_BIND_RENDER_TARGET, false)?;
        let depth_buffer = texture(
            &device,
            DXGI_FORMAT_D32_FLOAT,
            4,
            D3D11_BIND_DEPTH_STENCIL,
            false,
        )?;
        let resolved = texture(&device, FORMAT, 1, D3D11_BIND_FLAG(0), false)?;
        let staging = texture(&device, FORMAT, 1, D3D11_BIND_FLAG(0), true)?;
        let vertices = buffer(&device, vertices, D3D11_BIND_VERTEX_BUFFER)?;
        let indices = buffer(&device, indices, D3D11_BIND_INDEX_BUFFER)?;
        let motion = buffer(&device, &[0f32; 8], D3D11_BIND_CONSTANT_BUFFER)?;
        let vs = shader(source, s!("pose"), s!("vs_5_0"))?;
        let ps = shader(source, s!("shade"), s!("ps_5_0"))?;
        let elements = [s!("POSITION"), s!("NORMAL"), s!("TEXCOORD")].map(|semantic| {
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: semantic,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                ..Default::default()
            }
        });
        let mut layout = None;
        let mut vertex_shader = None;
        let mut pixel_shader = None;
        let mut target = None;
        let mut depth = None;
        let mut rasterizer = None;
        let mut blend = None;
        let mut read_depth = None;
        unsafe {
            // Steam is premultiplied and translucent. Keep the hand's depth
            // test, but allow wisps at different depths to overlap.
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&desc, Some(&mut blend))?;
            device.CreateDepthStencilState(
                &D3D11_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: D3D11_DEPTH_WRITE_MASK_ZERO,
                    DepthFunc: D3D11_COMPARISON_LESS,
                    ..Default::default()
                },
                Some(&mut read_depth),
            )?;
            device.CreateInputLayout(&elements, &vs, Some(&mut layout))?;
            device.CreateVertexShader(&vs, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(&ps, None, Some(&mut pixel_shader))?;
            device.CreateRenderTargetView(&color, None, Some(&mut target))?;
            device.CreateDepthStencilView(&depth_buffer, None, Some(&mut depth))?;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    MultisampleEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut rasterizer),
            )?;
            // D3D11 retains the bound interfaces for this context's lifetime.
            context.IASetInputLayout(layout.as_ref());
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetVertexBuffers(
                0,
                1,
                Some(&Some(vertices)),
                Some(&(size_of::<Vertex>() as u32)),
                Some(&0),
            );
            context.IASetIndexBuffer(&indices, DXGI_FORMAT_R32_UINT, 0);
            context.VSSetShader(vertex_shader.as_ref(), None);
            context.PSSetShader(pixel_shader.as_ref(), None);
            context.VSSetConstantBuffers(0, Some(&[Some(motion.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(motion.clone())]));
            context.RSSetState(rasterizer.as_ref());
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: WIDTH as f32,
                Height: HEIGHT as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]));
            context.OMSetRenderTargets(Some(&[target.clone()]), depth.as_ref());
        }
        Ok(Self {
            context,
            motion,
            field: None,
            background: None,
            color,
            target: target.unwrap(),
            depth: depth.unwrap(),
            resolved,
            staging,
            blend: blend.unwrap(),
            read_depth: read_depth.unwrap(),
            translucent_start,
            count,
        })
    }

    // Optional second vertex constant buffer for a spatially varying field.
    pub fn set_field(&mut self, data: &[[[f32; 4]; 2]]) -> Result<()> {
        unsafe {
            if let Some((field, len)) = &self.field {
                assert_eq!(*len, data.len());
                self.context
                    .UpdateSubresource(field, 0, None, data.as_ptr().cast(), 0, 0);
            } else {
                let field = buffer(&self.context.GetDevice()?, data, D3D11_BIND_CONSTANT_BUFFER)?;
                self.context
                    .VSSetConstantBuffers(1, Some(&[Some(field.clone())]));
                self.field = Some((field, data.len()));
            }
        }
        Ok(())
    }

    // The Water shader reads a small BGRA patch in physical screen pixels.
    pub fn set_background(&mut self, w: u32, h: u32, bytes: &[u8]) -> Result<()> {
        assert_eq!(bytes.len(), (w * h * 4) as usize);
        unsafe {
            if self.background.as_ref().map(|(_, size)| *size) != Some((w, h)) {
                let device = self.context.GetDevice()?;
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    ArraySize: 1,
                    MipLevels: 1,
                    Format: FORMAT,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    ..Default::default()
                };
                let mut tex = None;
                device.CreateTexture2D(&desc, None, Some(&mut tex))?;
                let tex = tex.unwrap();
                let mut view = None;
                device.CreateShaderResourceView(&tex, None, Some(&mut view))?;
                self.context.PSSetShaderResources(0, Some(&[view]));
                self.background = Some((tex, (w, h)));
            }
            let (texture, _) = self.background.as_ref().unwrap();
            self.context
                .UpdateSubresource(texture, 0, None, bytes.as_ptr().cast(), w * 4, 0);
        }
        Ok(())
    }

    pub fn draw(&self, pose: [f32; 4], orientation: [f32; 4], image: &mut Pixmap) -> Result<()> {
        let ctx = &self.context;
        let constants = [pose, orientation];
        assert_eq!((image.width(), image.height()), (WIDTH, HEIGHT));
        unsafe {
            ctx.UpdateSubresource(&self.motion, 0, None, constants.as_ptr().cast(), 0, 0);
            ctx.ClearRenderTargetView(&self.target, &[0.; 4]);
            ctx.ClearDepthStencilView(&self.depth, D3D11_CLEAR_DEPTH.0 as u32, 1., 0);
            ctx.OMSetBlendState(None, None, u32::MAX);
            ctx.OMSetDepthStencilState(None, 0);
            ctx.DrawIndexed(self.translucent_start, 0, 0);
            if self.translucent_start < self.count {
                ctx.OMSetBlendState(&self.blend, None, u32::MAX);
                ctx.OMSetDepthStencilState(&self.read_depth, 0);
                ctx.DrawIndexed(
                    self.count - self.translucent_start,
                    self.translucent_start,
                    0,
                );
            }
            ctx.ResolveSubresource(&self.resolved, 0, &self.color, 0, FORMAT);
            ctx.CopyResource(&self.staging, &self.resolved);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let row_bytes = WIDTH as usize * 4;
            for (row, dst) in image.data_mut().chunks_exact_mut(row_bytes).enumerate() {
                let src = mapped
                    .pData
                    .cast::<u8>()
                    .add(row * mapped.RowPitch as usize);
                dst.copy_from_slice(slice::from_raw_parts(src, row_bytes));
            }
            ctx.Unmap(&self.staging, 0);
        }
        Ok(())
    }
}

// Sample the opaque silhouette, excluding haze, then soften the small mask.
// The cast shadow follows the moving surface even on a light desktop.
pub fn update_shadow(frame: &Pixmap, shadow: &mut Pixmap) {
    shadow_mask(frame, shadow, 180, 2);
}

pub fn shadow_mask(frame: &Pixmap, shadow: &mut Pixmap, cutoff: u8, strength: u8) {
    let w = shadow.width() as usize;
    let h = shadow.height() as usize;
    let mut mask = [0u8; (WIDTH * HEIGHT / 64) as usize];
    for (i, alpha) in mask.iter_mut().enumerate() {
        let x = (i % w) * 8 + 4;
        let y = (i / w) * 8 + 4;
        *alpha = u8::from(frame.data()[(y * WIDTH as usize + x) * 4 + 3] > cutoff);
    }
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let mut sum = 0;
            for row in y - 2..=y + 2 {
                let mid = row * w + x;
                sum += mask[mid - 2..=mid + 2].iter().sum::<u8>();
            }
            shadow.data_mut()[(y * w + x) * 4 + 3] = sum * strength;
        }
    }
}
