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
- `while`, C-style `for`, `break` and `continue`
- Classes, object construction, instance/static properties and methods
- Closures with explicit `use (...)` captures, arrow functions and callable objects
- Typed parameters, basic scalar/array defaults, variadic parameters and argument unpacking
- Associative arrays, key/value `foreach`, array union/merge and common array helpers
- Basic PCRE-compatible `preg_match` and `preg_replace_callback` using Rust's regex engine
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

This is **not a complete PHP 8 runtime** and cannot run arbitrary PHP applications. The official Flight PHP Framework core has now been smoke-tested against its upstream `flight/autoload.php`: a real `Flight::route()` handler executes through the RustPHP development server for an HTTP request. This is a working compatibility slice, not a claim of full Flight or PHP compatibility. Namespace resolution is still partial; exceptions, references, generators, sessions, many standard-library functions, PHP extensions and Composer's generated autoloader are not fully supported. User-defined functions currently run in the AST interpreter, not the bytecode VM. The bytecode format is an internal instruction set; persistent executable bytecode and a loader are future work.

## Flight PHP Framework smoke test

RustPHP can execute the official Flight core bootstrap and a basic HTTP route. Point the example at an upstream Flight checkout containing `flight/autoload.php`:

```php
<?php
require_once '/path/to/flight/flight/autoload.php';

Flight::route('/hello', function () {
    echo 'Flight is running';
});

Flight::start();
```

Save it as `public/index.php`, then run:

```sh
rustphp --serve 127.0.0.1:8080 public
```

Open <http://127.0.0.1:8080/hello>. This exercises the real Flight autoloader, Engine, Router, Request, Route and callback dispatch. More advanced Flight features may still encounter unsupported PHP behavior.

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

## Bilingual encyclopedia demo

A large English/Russian encyclopedia example with 698 full-text imported Wikipedia articles is available in [`examples/wiki`](examples/wiki/README.md). After cloning, restore its compressed source/data bundle with `./examples/wiki/restore-bundle.sh`; then run it with `cargo run --release -- --serve 127.0.0.1:19082 examples/wiki`. See the example README for article attribution and CC BY-SA 4.0 details.
