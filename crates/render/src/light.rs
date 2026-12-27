#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Light {
    White,
    Highlights,
}

impl Light {
    pub(crate) fn shader(
        self,
        device: &wgpu::Device,
        name: &str,
        source: &str,
    ) -> wgpu::ShaderModule {
        let common = include_str!("light.wgsl");
        let is_hdr = self == Self::Highlights;
        let code = format!("const HDR: bool = {is_hdr};\n{common}\n{source}");
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(code.into()),
        })
    }
}
