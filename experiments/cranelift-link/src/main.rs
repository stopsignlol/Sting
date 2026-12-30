//! Track B: emit one COFF object whose exported `main` returns 42.
//!
//! This is not the Sting compiler. It does not use LLVM.

use std::env;
use std::fs;
use std::process;

use cranelift_codegen::ir::{types, AbiParam, InstBuilder, UserFuncName};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{default_libcall_names, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};

fn main() {
    if let Err(err) = run() {
        eprintln!("cranelift-link: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let out = env::args()
        .nth(1)
        .unwrap_or_else(|| "ret42.obj".to_string());

    let mut flag_builder = settings::builder();
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag is_pic: {e}"))?;
    let isa_builder = cranelift_native::builder()
        .map_err(|msg| format!("host ISA unsupported: {msg}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("ISA finish: {e}"))?;

    let builder = ObjectBuilder::new(isa, "ret42", default_libcall_names())
        .map_err(|e| format!("ObjectBuilder: {e}"))?;
    let mut module = ObjectModule::new(builder);

    // int main(void) { return 42; }
    let mut main_sig = module.make_signature();
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| format!("declare main: {e}"))?;

    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    ctx.func.name = UserFuncName::user(0, main_id.as_u32());

    let mut func_ctx = FunctionBuilderContext::new();
    {
        let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
        let block = bcx.create_block();
        bcx.switch_to_block(block);
        bcx.append_block_params_for_function_params(block);
        let forty_two = bcx.ins().iconst(types::I32, 42);
        bcx.ins().return_(&[forty_two]);
        bcx.seal_all_blocks();
        bcx.finalize(module.target_config());
    }

    module
        .define_function(main_id, &mut ctx)
        .map_err(|e| format!("define main: {e}"))?;
    module.clear_context(&mut ctx);

    let product = module.finish();
    let bytes = product
        .emit()
        .map_err(|e| format!("emit object: {e}"))?;

    if bytes.len() < 2 {
        return Err("emitted object is too short".into());
    }
    let machine = u16::from_le_bytes([bytes[0], bytes[1]]);
    if machine != 0x8664 {
        return Err(format!(
            "expected AMD64 COFF machine 0x8664, got 0x{machine:04x}"
        ));
    }

    fs::write(&out, &bytes).map_err(|e| format!("write {out}: {e}"))?;
    println!("wrote {out}: {} bytes, COFF AMD64", bytes.len());
    Ok(())
}
