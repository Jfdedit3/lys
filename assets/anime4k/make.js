// Writes the files of this folder from the package anime4k-webgpu 1.0.0, which only runs with its 3.4 MB of code:
//   npm install --no-save anime4k-webgpu@1.0.0 && node assets/anime4k/make.js
// Its pipelines are built on a device that only notes what it is asked for. Lys replays these steps in pages/player.js.
const fs = require('fs'), path = require('path');
const lib = require('anime4k-webgpu');
global.GPUTextureUsage = { COPY_SRC: 1, COPY_DST: 2, TEXTURE_BINDING: 4, STORAGE_BINDING: 8, RENDER_ATTACHMENT: 16 };
global.GPUBufferUsage = { COPY_DST: 8, UNIFORM: 64 };
global.GPUShaderStage = { VERTEX: 1, FRAGMENT: 2, COMPUTE: 4 };
const MODES = { fast: ['CNNM', 'CNNx2M'], a: ['ModeA'], b: ['ModeB'], c: ['ModeC'] };
const W = 640, H = 360;

for (const [mode, names] of Object.entries(MODES)) {
  const programs = [], layouts = [], textures = [], passes = [];
  const add = (list, x) => { const i = list.findIndex(y => JSON.stringify(y) === JSON.stringify(x)); return i < 0 ? list.push(x) - 1 : i; };
  const texture = ({ size, format, usage }) => {
    if (size[0] / W !== size[1] / H) throw Error('size');
    const index = textures.push([size[0] / W, format, usage]) - 1;
    return { width: size[0], height: size[1], createView: () => index, destroy() {} };
  };
  const none = name => () => { throw Error(name); };
  const device = {
    createTexture: texture,
    createShaderModule: ({ code }) => code.replaceAll('\r\n', '\n').replace(/[ \t]+$/gm, ''),
    createBindGroupLayout: ({ entries }) => ({ layout: add(layouts, entries) }),
    createPipelineLayout: ({ bindGroupLayouts: [x] }) => x,
    createComputePipeline: ({ layout, compute }) => ({ layout, program: add(programs, { compute: [compute.module, compute.entryPoint] }) }),
    createRenderPipeline: ({ layout, vertex, fragment }) => ({
      layout, program: add(programs, { vertex: [vertex.module, vertex.entryPoint], fragment: [fragment.module, fragment.entryPoint], format: fragment.targets[0].format }),
    }),
    createSampler: () => 'sampler',
    createBindGroup: ({ entries }) => entries.map(e => [e.binding, e.resource === 'sampler' ? -1 : e.resource]),
    createBuffer: none('buffer'),
    queue: { writeBuffer: none('writeBuffer') },
  };
  // The first texture is the picture of the video.
  let input = texture({ size: [W, H], format: 'rgba16float', usage: 4 | 16 });
  const steps = names.map(name => {
    const step = new lib[name]({ device, inputTexture: input, nativeDimensions: { width: W, height: H }, targetDimensions: { width: W * 2, height: H * 2 } });
    input = step.getOutputTexture();
    return step;
  });
  const begin = compute => descriptor => {
    let pipeline, group;
    const end = more => passes.push({ program: pipeline.program, layout: pipeline.layout.layout, group, ...more });
    return {
      setPipeline: x => { pipeline = x; }, setBindGroup: (_, x) => { group = x; }, end() {},
      dispatchWorkgroups: (x, y) => {
        // In groups of 8 pixels of a texture that has this size.
        if (!compute || x * 8 % W || y * 8 % H) throw Error('dispatch');
        // The library asks for more than the texture that it writes has, whose program leaves out the rest.
        const [out] = group.filter(([binding]) => layouts[pipeline.layout.layout][binding].storageTexture);
        end({ scale: Math.min(x * 8 / W, textures[out[1]][0]) });
      },
      draw: n => { if (n !== 6) throw Error('draw'); end({ target: descriptor.colorAttachments[0].view }); },
    };
  };
  const encoder = { beginComputePass: begin(true), beginRenderPass: begin(false) };
  for (const step of steps) step.pass(encoder);
  const file = path.join(__dirname, mode + '.json');
  fs.writeFileSync(file, JSON.stringify({ output: input.createView(), textures, layouts, programs, passes }) + '\n');
  console.log(mode, textures.length, 'textures', passes.length, 'passes', fs.statSync(file).size >> 10, 'KB');
}
