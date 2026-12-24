use napi::{
    Env,
    bindgen_prelude::{Array, Object, Result, Utf16String},
};
use napi_derive::napi;
use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_from_estree::{Options, from_estree};

#[napi(js_name = "generate")]
pub fn generate(
    env: Env, program: Object, comments: Option<Array>, source_text: Option<Utf16String>,
) -> Result<String> {
    let arena = Allocator::default();
    let ast = from_estree(
        &env,
        program,
        comments,
        source_text,
        &arena,
        &Options::default(),
    )?;
    Ok(Codegen::new().build(&ast).code)
}
