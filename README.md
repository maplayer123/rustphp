# RustPHP

An experimental PHP-compatible interpreter written in Rust. The goal is to build a progressively broader PHP 8 language runtime while keeping the implementation in Rust.

This is a hobby and learning project, not the official PHP engine and not a drop-in replacement for PHP.

## Build

```sh
cargo build --release
```

## CLI

```sh
rustphp script.php                 # AST interpreter
rustphp --check script.php         # syntax check
rustphp --vm script.php            # compile to bytecode and run on the VM
rustphp --compile script.php       # emit a readable .rbc instruction listing
rustphp --disassemble script.php.rbc
rustphp -r '<?php echo 6 * 7; ?>'
```

The current `.rbc` output is a human-readable bytecode listing, not yet a portable serialized executable. `--vm` compiles and executes the generated instructions directly in memory.

## Run an example

```sh
./target/release/rustphp examples/hello.php
```

More examples are available in `examples/`.

## Implemented subset

- PHP opening and closing tags (`<?php`, `?>`)
- `echo` with comma-separated expressions
- Variables and assignment
- Strings, numbers, booleans and `null`
- Arithmetic, concatenation and comparisons
- Boolean operators and truthiness
- `if` / `else`
- `while` and C-style `for` loops
- AST-to-bytecode compiler with conditional and loop jump instructions
- Stack-based bytecode virtual machine (`--vm`)
- Syntax-check and bytecode listing CLI commands
- `PHP_EOL`
- `//` comments
- User-defined functions, parameters and return values (AST interpreter)
- Numeric arrays, indexing, append, `foreach` and `count()`
- Built-ins: `strlen`, `strtolower`, `strtoupper`, `trim`, `abs`, `round`, `htmlspecialchars`, `is_string`, `is_bool`, `is_null`, `is_array`, `is_numeric`
- `$_GET` query parameters and URL-encoded `$_POST` form fields in the development server

## Current limitations

This is **not yet PHP 8 compatible** and cannot run arbitrary PHP applications. Class declarations, static methods, closures, `require`/`require_once`, and several common control-flow constructs have initial support, but object construction, instance properties/methods, complete namespace resolution, exceptions, references, generators, sessions, the full standard library, extensions and Composer are not implemented yet. The official Flight PHP Framework is a compatibility target in active development, not a supported runtime yet; passing a syntax check does not mean Flight applications can execute. User-defined functions currently run in the AST interpreter, not the bytecode VM. The bytecode format is an internal instruction set; persistent executable bytecode and a loader are future work. PHP syntax and runtime behavior will be added in stages, with tests for each feature.

## Development

```sh
cargo fmt
cargo test
cargo build --release
```

## Built-in development web server

Run the small hobby-project site (including two runnable PHP examples):

```sh
cargo run -- --serve
# or, after building:
./target/release/rustphp --serve
```

Open <http://127.0.0.1:8080>. The server executes `.php` files for each request and serves common static files (HTML, CSS, JavaScript, images and text). The site source is in `examples/site/`; visit `/examples` for two small demos. You can choose a bind address and document root:

```sh
rustphp --serve 127.0.0.1:8080 examples/site
```

The server is intended for local development, not production hosting. It supports GET, URL-encoded POST and HEAD requests, serves static assets, and exposes query parameters and form-urlencoded request bodies to PHP scripts. Unknown extensionless paths are passed to the document root's index.php front controller, which is the entry-point pattern used by PHP frameworks such as Flight.

## License

MIT