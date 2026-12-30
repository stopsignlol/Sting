//! D11 size stub: use Cranelift to emit one COFF object.
//!
//! This is not the Sting compiler and not Phase 1. It exists only to
//! measure how large a host-only Cranelift codegen binary is.

use std::env;
use std::fs;
use std::process;

use cranelift_codegen::ir::{types, AbiParam, InstBuilder, UserFuncName};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{default_libcall_names, DataDescription, Linkage, Module};
use cranelift_object::{ObjectBuilder, ObjectModule};

const HELLO: &[u8] = b"hello, world\n\0";

fn main() {
    if let Err(err) = run() {
        eprintln!("d11-cranelift-stub: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let out = env::args().nth(1).unwrap_or_else(|| "hello.obj".to_string());

    let mut flag_builder = settings::builder();
    // Object files on Windows are not PIC in the Unix sense. The
    // published Cranelift examples disable PIC for the same reason.
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag is_pic: {e}"))?;
    let isa_builder = cranelift_native::builder()
        .map_err(|msg| format!("host ISA unsupported: {msg}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("ISA finish: {e}"))?;

    let builder = ObjectBuilder::new(isa, "d11_hello", default_libcall_names())
        .map_err(|e| format!("ObjectBuilder: {e}"))?;
    let mut module = ObjectModule::new(builder);

    let data_id = module
        .declare_data("hello_msg", Linkage::Local, false, false)
        .map_err(|e| format!("declare_data: {e}"))?;
    let mut data = DataDescription::new();
    data.define(HELLO.to_vec().into_boxed_slice());
    module
        .define_data(data_id, &data)
        .map_err(|e| format!("define_data: {e}"))?;

    // int puts(const char *);
    let mut puts_sig = module.make_signature();
    let ptr_ty = module.isa().pointer_type();
    puts_sig.params.push(AbiParam::new(ptr_ty));
    puts_sig.returns.push(AbiParam::new(types::I32));
    let puts_id = module
        .declare_function("puts", Linkage::Import, &puts_sig)
        .map_err(|e| format!("declare puts: {e}"))?;

    // int main(void) { puts("hello, world"); return 0; }
    let mut main_sig = module.make_signature();
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| format!("declare main: {e}"))?;

    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    ctx.func.name = UserFuncName::user(0, main_id.as_u32());

    let puts_ref = module.declare_func_in_func(puts_id, &mut ctx.func);
    let hello_gv = module.declare_data_in_func(data_id, &mut ctx.func);

    let mut func_ctx = FunctionBuilderContext::new();
    {
        let mut bcx = FunctionBuilder::new(&mut ctx.func, &mut func_ctx);
        let block = bcx.create_block();
        bcx.switch_to_block(block);
        bcx.append_block_params_for_function_params(block);
        let hello_ptr = bcx.ins().symbol_value(ptr_ty, hello_gv);
        bcx.ins().call(puts_ref, &[hello_ptr]);
        let zero = bcx.ins().iconst(types::I32, 0);
        bcx.ins().return_(&[zero]);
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
    // COFF objects start with the machine type. AMD64 is 0x8664.
    let machine = u16::from_le_bytes([bytes[0], bytes[1]]);
    if machine != 0x8664 {
        return Err(format!(
            "expected AMD64 COFF machine 0x8664, got 0x{machine:04x}"
        ));
    }
    if !contains(&bytes, b"hello, world") {
        return Err("emitted object does not contain the hello string".into());
    }

    fs::write(&out, &bytes).map_err(|e| format!("write {out}: {e}"))?;
    println!(
        "wrote {out}: {} bytes, COFF AMD64, hello string present",
        bytes.len()
    );
    Ok(())
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}
