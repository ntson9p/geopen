//! Floor cost of: hand-written renderer on raw WebGL2 (instanced, anti-aliased segments).
use wasm_bindgen::prelude::*;
use web_sys::{WebGl2RenderingContext as Gl, WebGlProgram};

const VS: &str = "#version 300 es
layout(location=0) in vec4 seg; uniform vec2 res; out float d;
void main(){ vec2 a=seg.xy,b=seg.zw,t=normalize(b-a),n=vec2(-t.y,t.x);
 float s=float(gl_VertexID&1)*2.-1., e=float(gl_VertexID>>1);
 vec2 p=mix(a,b,e)+n*s*2.; d=s*2.; gl_Position=vec4(p/res*2.-1.,0,1);}";
const FS: &str = "#version 300 es
precision highp float; in float d; out vec4 o;
void main(){ o=vec4(0,0,0,1.-smoothstep(.75,1.75,abs(d))); }";

#[wasm_bindgen]
pub struct R { gl: Gl, prog: WebGlProgram }

#[wasm_bindgen]
impl R {
    #[wasm_bindgen(constructor)]
    pub fn new(gl: Gl) -> Result<R, JsValue> {
        let prog = gl.create_program().ok_or("program")?;
        for (kind, src) in [(Gl::VERTEX_SHADER, VS), (Gl::FRAGMENT_SHADER, FS)] {
            let s = gl.create_shader(kind).ok_or("shader")?;
            gl.shader_source(&s, src);
            gl.compile_shader(&s);
            gl.attach_shader(&prog, &s);
        }
        gl.link_program(&prog);
        if !gl.get_program_parameter(&prog, Gl::LINK_STATUS).is_truthy() {
            return Err(gl.get_program_info_log(&prog).unwrap_or_default().into());
        }
        gl.bind_vertex_array(gl.create_vertex_array().as_ref());
        gl.bind_buffer(Gl::ARRAY_BUFFER, gl.create_buffer().as_ref());
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 4, Gl::FLOAT, false, 0, 0);
        gl.vertex_attrib_divisor(0, 1);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        Ok(R { gl, prog })
    }
    pub fn draw(&self, segs: &[f32], w: f32, h: f32) {
        let gl = &self.gl;
        gl.clear_color(1.0, 1.0, 1.0, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        gl.use_program(Some(&self.prog));
        gl.uniform2f(gl.get_uniform_location(&self.prog, "res").as_ref(), w, h);
        let a = js_sys::Float32Array::from(segs);
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &a, Gl::DYNAMIC_DRAW);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, (segs.len() / 4) as i32);
    }
}
