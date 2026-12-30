"""Run against a trusted, patched Sting checkout. Requires GCC on Linux."""
import ctypes as c, random, subprocess, tempfile, sys
from pathlib import Path
s=(Path(sys.argv[1])/'compiler/src/codegen.rs').read_text()
runtime=s.split('const RT_BUF: &str = r#"',1)[1].split('"#;',1)[0]
with tempfile.TemporaryDirectory() as tmp:
    src=Path(tmp)/'buf.c'
    src.write_text(''.join('#include <'+h+'.h>\n' for h in 'stdint stdio stdlib string limits'.split())+runtime.replace('static int32_t buf_', 'int32_t buf_').replace('static int64_t buf_', 'int64_t buf_'))
    subprocess.run(['gcc','-std=c11','-O2','-fPIC','-shared','-fsanitize=undefined','-fno-sanitize-recover=all',str(src),'-o',str(src)+'.so'],check=True)
    lib=c.CDLL(str(src)+'.so')
    rng=random.Random(70)
    for width in (2,4):
        read=getattr(lib,f'buf_u{width*8}_le')
        write=getattr(lib,f'buf_put_u{width*8}_le')
        read.restype=c.c_int64
        write.argtypes=[c.c_int32,c.c_int32,c.c_uint32]
        assert read(-5,0)==write(-5,0,1)==-5
        assert read(0,0)==write(0,0,1)==-1
        h=lib.buf_new(16)
        assert h>0 and read(h,0)==write(h,0,1)==-3
        data=bytearray(range(16))
        for x in data: lib.buf_push(h,x)
        for i in range(5000):
            offset=rng.choice([-2147483648,2147483647]) if i%10==0 else rng.randrange(-1,17)
            v=rng.choice([0,65535,65536,4294967295]) if i%3==0 else rng.getrandbits(width*8)
            valid=0<=offset<=16-width
            rc=-3 if not valid else (-1 if width==2 and v>65535 else 0)
            assert write(h,offset,v)==rc
            if not rc: data[offset:offset+width]=v.to_bytes(width,'little')
            assert read(h,offset)==(int.from_bytes(data[offset:offset+width],'little') if valid else -3)
            assert bytes(lib.buf_get(h,j) for j in range(16))==data
        lib.buf_free(h)
        assert read(h,0)==write(h,0,1)==-1
print('10,000 differential cases passed plus handle checks')
