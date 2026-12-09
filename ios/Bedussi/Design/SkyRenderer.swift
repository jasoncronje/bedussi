import Metal
import QuartzCore
import simd

/// Draws the sky with Metal into a `CAMetalLayer`: colour spots that drift,
/// warp and swirl under film grain. The renderer and shader Mailussi draws
/// its Inbox Zero sky with. nil when the device has no Metal.
final class SkyRenderer {
    static let shared = SkyRenderer()

    let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    static let pixelFormat = MTLPixelFormat.bgra8Unorm

    /// Organic warp of the spots, the vortex around the centre and the grain
    /// on the spots' edges, each 0 to 1.
    private static let distortion: Float = 0.85
    private static let swirl: Float = 0.5
    private static let grainMixer: Float = 0.3

    private init?() {
        guard let device = MTLCreateSystemDefaultDevice(),
              let queue = device.makeCommandQueue(),
              let library = try? device.makeLibrary(source: Self.source, options: nil)
        else { return nil }
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = library.makeFunction(name: "skyVertex")
        descriptor.fragmentFunction = library.makeFunction(name: "skyFragment")
        descriptor.colorAttachments[0].pixelFormat = Self.pixelFormat
        guard let pipeline = try? device.makeRenderPipelineState(descriptor: descriptor) else { return nil }
        self.device = device
        self.queue = queue
        self.pipeline = pipeline
    }

    /// One frame into the layer. `colors` are sRGB, 2 to 10 of them; `time`
    /// is animation seconds; `grain` is the film grain over everything, 0 to 1.
    func draw(_ colors: [SIMD3<Float>], grain: Float, time: Double, in layer: CAMetalLayer) {
        let size = layer.drawableSize
        guard size.width >= 1, size.height >= 1,
              let drawable = layer.nextDrawable(),
              let buffer = queue.makeCommandBuffer()
        else { return }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = drawable.texture
        pass.colorAttachments[0].loadAction = .dontCare
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = buffer.makeRenderCommandEncoder(descriptor: pass) else { return }
        var uniforms = Self.uniforms(colors, grain: grain, time: time, size: size, scale: layer.contentsScale)
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBytes(&uniforms, length: uniforms.count * MemoryLayout<Float>.stride, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        buffer.present(drawable)
        buffer.commit()
    }

    /// Laid out as `SkyUniforms` in the shader: 10 colours, then the rest,
    /// padded to the struct's 16-byte alignment.
    private static func uniforms(_ colors: [SIMD3<Float>], grain: Float, time: Double, size: CGSize, scale: CGFloat) -> [Float] {
        var values: [Float] = []
        for index in 0..<10 {
            guard index < colors.count else { values += [0, 0, 0, 0]; continue }
            values += [colors[index].x, colors[index].y, colors[index].z, 1]
        }
        values += [
            Float(size.width), Float(size.height), Float(time.truncatingRemainder(dividingBy: 3_600)), Float(min(colors.count, 10)),
            distortion, swirl, grainMixer, grain,
            Float(max(scale, 1)), 1, 0, 0,
        ]
        return values
    }

    /// Paper Shaders' Mesh Gradient fragment shader, ported from GLSL to
    /// Metal. Changed: the object box is the whole view, grain follows
    /// points rather than the box, and the output is opaque.
    ///
    /// From Paper Shaders (https://github.com/paper-design/shaders,
    /// packages/shaders/src/shaders/mesh-gradient.ts), licensed under the
    /// Apache License, Version 2.0: https://www.apache.org/licenses/LICENSE-2.0
    static let source = """
    #include <metal_stdlib>
    using namespace metal;

    struct SkyUniforms {
        float4 colors[10];
        float2 size;
        float time;
        float colorsCount;
        float distortion;
        float swirl;
        float grainMixer;
        float grainOverlay;
        float pointScale;
        float intensity;
    };

    vertex float4 skyVertex(uint vid [[vertex_id]]) {
        float2 p = float2((vid << 1) & 2, vid & 2);
        return float4(p * 2.0 - 1.0, 0.0, 1.0);
    }

    static float2 rotate(float2 uv, float th) {
        return float2x2(float2(cos(th), sin(th)), float2(-sin(th), cos(th))) * uv;
    }

    static float hash21(float2 p) {
        p = fract(p * float2(0.3183099, 0.3678794)) + 0.1;
        p += dot(p, p + 19.19);
        return fract(p.x * p.y);
    }

    static float valueNoise(float2 st) {
        float2 i = floor(st);
        float2 f = fract(st);
        float a = hash21(i);
        float b = hash21(i + float2(1.0, 0.0));
        float c = hash21(i + float2(0.0, 1.0));
        float d = hash21(i + float2(1.0, 1.0));
        float2 u = f * f * (3.0 - 2.0 * f);
        return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
    }

    static float2 getPosition(int i, float t) {
        float a = float(i) * .37;
        float b = .6 + fract(float(i) / 3.) * .9;
        float c = .8 + fract(float(i + 1) / 4.);
        return .5 + .5 * float2(sin(t * b + a), cos(t * c + a * 1.5));
    }

    fragment float4 skyFragment(float4 position [[position]], constant SkyUniforms &u [[buffer(0)]]) {
        float2 uv = float2(position.x / u.size.x, 1.0 - position.y / u.size.y);
        float2 grainUV = position.xy / u.pointScale;

        float mixerGrain = 0.;
        if (u.grainMixer > 0.) {
            mixerGrain = .4 * u.grainMixer * (valueNoise(grainUV) - .5);
        }

        const float firstFrameOffset = 41.5;
        float t = .5 * (u.time + firstFrameOffset);

        float radius = smoothstep(0., 1., length(uv - .5));
        float center = 1. - radius;
        for (float i = 1.; i <= 2.; i++) {
            uv.x += u.distortion * center / i * sin(t + i * .4 * smoothstep(.0, 1., uv.y)) * cos(.2 * t + i * 2.4 * smoothstep(.0, 1., uv.y));
            uv.y += u.distortion * center / i * cos(t + i * 2. * smoothstep(.0, 1., uv.x));
        }

        float2 uvRotated = rotate(uv - .5, -3. * u.swirl * radius) + .5;

        float3 color = float3(0.);
        float totalWeight = 0.;
        for (int i = 0; i < 10; i++) {
            if (i >= int(u.colorsCount)) break;
            float2 pos = getPosition(i, t) + mixerGrain;
            float dist = pow(length(uvRotated - pos), 3.5);
            float weight = 1. / (dist + 1e-3);
            color += u.colors[i].rgb * weight;
            totalWeight += weight;
        }
        color /= max(1e-4, totalWeight);

        if (u.grainOverlay > 0.) {
            float grain = valueNoise(rotate(grainUV, 1.) + float2(3.));
            grain = mix(grain, valueNoise(rotate(grainUV, 2.) + float2(-1.)), .5);
            grain = pow(grain, 1.3);
            float grainV = grain * 2. - 1.;
            float strength = pow(u.grainOverlay * abs(grainV), .8);
            color = mix(color, float3(step(0., grainV)), .35 * strength);
        }

        color += 1. / 256. * (fract(sin(dot(.014 * position.xy, float2(12.9898, 78.233))) * 43758.5453123) - .5);
        return float4(color, 1.0);
    }
    """
}
