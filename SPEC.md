# Spec (this compiler slice)

This is the language the seed compiler in `compiler/` actually implements. It is
Rust-familiar by user override. It is **not** a freeze of Sting's surface syntax
(D7), generics (D6), traits, ownership, or the memory model (D3).

File extension: `.sting`. Entry point: `fn main() -> i32`. The process exit code
is `main`'s return value.

## Implemented

```
program     := fn*
fn          := "fn" ident "(" params? ")" "->" type "{" stmt* "}"
params      := param ("," param)*
param       := ident ":" type
type        := "i32"
stmt        := let | assign | return | if | while | expr ";"
let         := "let" "mut"? ident ":" type "=" expr ";"
assign      := ident "=" expr ";"
return      := "return" expr ";"
if          := "if" expr "{" stmt* "}" ("else" (if | "{" stmt* "}"))?
while       := "while" expr "{" stmt* "}"
expr        := cmp
cmp         := add (("==" | "!=" | "<" | "<=" | ">" | ">=") add)*
add         := mul (("+" | "-") mul)*
mul         := unary (("*" | "/") unary)*
unary       := "-" unary | primary
primary     := int | ident ("(" args? ")")? | "(" expr ")"
```

- Semicolons are required. There is no implicit return from a trailing expression.
- Comments: `//` to end of line, nested `/* ... */`.
- Integer literals are decimal only and must fit in `i32`.
- Identifiers are ASCII `[A-Za-z_][A-Za-z0-9_]*`.
- `if` / `while` conditions are `i32`: `0` is false, nonzero is true.
- Comparisons yield `0` or `1`.
- `*` binds tighter than `+` / `-`. Unary `-` binds tighter than `*`.
- Functions may be called before they are defined. `main` takes no parameters.
- `let` bindings are immutable unless `let mut`. Assignment to an immutable
  binding is an error. Nested `if` / `while` bodies are new scopes.

## Unsupported (hard error, never ignored)

Anything not in the grammar above. In particular:

- Other types (`i64`, `bool`, `str`, tuples, arrays, slices, pointers, references)
- String and character literals, hex/binary/float literals
- `struct`, `enum`, `impl`, `trait`, `use`, `mod`, `pub`, `match`, `for`, `loop`
- `break`, `continue`, `const`, `static`, `unsafe`, generics, lifetimes
- Methods, fields, `self`, modules, macros, attributes
- Logical `!` / `&&` / `||` (use `== 0` and integer values)
- Implicit returns, omitted types, omitted semicolons

The lexer and parser reject these with `error:` plus `file:line:col`. The
compiler does not emit an exe.

## Semantics that are still open

Division is C11 `int32_t` division (toward zero). Signed overflow in generated C
is not defined by this spec. Falling off a function without `return` is not
diagnosed; the C compiler's behavior applies. None of this is the Sting ABI.
