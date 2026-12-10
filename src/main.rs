mod ast;
mod compiler;
mod parser;
mod runtime;
mod server;
mod token;
mod vm;

use compiler::{Compiler, disassemble};
use parser::Parser;
use runtime::Runtime;
use std::{env, fs, path::PathBuf, process};
use token::lex;
use vm::Vm;

fn parse(source: &str) -> Result<Vec<ast::Stmt>, String> {
    Parser::new(lex(source)?).parse()
}
fn execute(source: &str) -> Result<String, String> {
    Runtime::new().run(&parse(source)?)
}
fn compile(source: &str) -> Result<Vec<compiler::Instruction>, String> {
    Ok(Compiler::new().compile(&parse(source)?))
}
fn usage() -> ! {
    eprintln!(
        "RustPHP 8 (experimental)\nUsage:\n  rustphp <file.php>             Execute with AST interpreter\n  rustphp --vm <file.php>        Compile to bytecode and execute on VM\n  rustphp --check <file.php>     Syntax check\n  rustphp --compile <file.php>   Compile and write <file.php>.rbc\n  rustphp --disassemble <file>   Print bytecode listing\n  rustphp -r '<php code>'        Execute inline PHP\n  rustphp --serve [addr] [root] Start local PHP web server (default 127.0.0.1:8080 examples/site)"
    );
    process::exit(2)
}
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result: Result<(), String> = (|| {
        match args.as_slice() {
            [flag] if flag == "--serve" => server::serve("127.0.0.1:8080", "examples/site")?,
            [flag, address] if flag == "--serve" => server::serve(address, "examples/site")?,
            [flag, address, root] if flag == "--serve" => server::serve(address, root)?,
            [flag, path] if flag == "-r" => print!("{}", execute(path)?),
            [path] => {
                let source = fs::read_to_string(path).map_err(|e| e.to_string())?;
                let statements = parse(&source)?;
                print!(
                    "{}",
                    Runtime::with_script_path(std::path::Path::new(path)).run(&statements)?
                );
            }
            [flag, path] if flag == "--check" => {
                parse(&fs::read_to_string(path).map_err(|e| e.to_string())?)?;
                println!("No syntax errors detected in {path}");
            }
            [flag, path] if flag == "--vm" => {
                let code = compile(&fs::read_to_string(path).map_err(|e| e.to_string())?)?;
                print!("{}", Vm::new().run(&code)?);
            }
            [flag, path] if flag == "--compile" => {
                let code = compile(&fs::read_to_string(path).map_err(|e| e.to_string())?)?;
                let output = PathBuf::from(format!("{path}.rbc"));
                fs::write(&output, disassemble(&code)).map_err(|e| e.to_string())?;
                println!(
                    "Compiled {} instructions -> {}",
                    code.len(),
                    output.display()
                );
            }
            [flag, path] if flag == "--disassemble" => {
                print!("{}", fs::read_to_string(path).map_err(|e| e.to_string())?)
            }
            _ => usage(),
        }
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("RustPHP fatal error: {error}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{compile, execute};
    use crate::{parser::Parser, runtime::Runtime, token::lex, vm::Vm};
    use std::collections::HashMap;
    #[test]
    fn parses_and_runs_static_class_methods_and_closures() {
        let source = r#"<?php
            class Flight {
                public static function route($path, $handler) {
                    $handler();
                }
                public static function start() {
                    echo " started";
                }
            }
            Flight::route('/', function () {
                echo 'hello world!';
            });
            Flight::start();
        ?>"#;
        assert_eq!(execute(source).unwrap(), "hello world! started");
    }
    #[test]
    fn invokes_closure_stored_in_variable() {
        let source = "<?php $callback = function() { echo 'called'; }; $callback(); ?>";
        assert_eq!(execute(source).unwrap(), "called");
    }
    #[test]
    fn static_arrow_closure_executes() {
        let source = "<?php $double = static fn(int $x): int => $x * 2; echo $double(21); ?>";
        assert_eq!(execute(source).unwrap(), "42");
    }
    #[test]
    fn elseif_chain_executes() {
        let source = "<?php $n = 2; if ($n == 1) { echo 'one'; } elseif ($n == 2) { echo 'two'; } elseif ($n == 3) { echo 'three'; } else { echo 'other'; } ?>";
        assert_eq!(execute(source).unwrap(), "two");
    }
    #[test]
    fn require_once_uses_script_directory_and_runs_once() {
        let dir =
            std::env::temp_dir().join(format!("rustphp-flight-require-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let included = dir.join("included.php");
        std::fs::write(&included, "<?php echo 'included'; ?>").unwrap();
        let main = dir.join("index.php");
        let source = "<?php require_once __DIR__ . '/included.php'; require_once __DIR__ . '/included.php'; echo '!'; ?>";
        let statements = super::parse(source).unwrap();
        let result = Runtime::with_script_path(&main).run(&statements).unwrap();
        assert_eq!(result, "included!");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn switch_statement_selects_matching_case() {
        let source = "<?php $n = 2; switch ($n) { case 1: echo 'one'; break; case 2: echo 'two'; break; default: echo 'other'; } ?>";
        assert_eq!(execute(source).unwrap(), "two");
    }
    #[test]
    fn nested_numeric_array_assignment_works() {
        let source = "<?php $items = [[]]; $items[0][1] = 'value'; echo $items[0][1]; ?>";
        assert_eq!(execute(source).unwrap(), "value");
    }
    #[test]
    fn closure_captures_variables_by_value() {
        let source = r#"<?php $message = 'captured'; $callback = function () use ($message) { echo $message; }; $message = 'changed'; $callback(); ?>"#;
        assert_eq!(execute(source).unwrap(), "captured");
    }
    #[test]
    fn closure_reference_capture_updates_outer_variable() {
        let source = r#"<?php $ids = []; $remember = function ($id) use (&$ids) { $ids[$id] = null; }; $remember('Ada'); echo count($ids); ?>"#;
        assert_eq!(execute(source).unwrap(), "1");
    }
    #[test]
    fn optional_array_parameter_uses_its_default() {
        let source =
            "<?php function count_items($items = []) { echo count($items); } count_items(); ?>";
        assert_eq!(execute(source).unwrap(), "0");
    }
    #[test]
    fn foreach_binds_associative_keys_and_values() {
        let source = "<?php $items = ['only' => 'one']; foreach ($items as $key => $value) { echo $key, $value; } ?>";
        assert_eq!(execute(source).unwrap(), "onlyone");
    }
    #[test]
    fn loop_break_and_continue_are_honored() {
        let source = "<?php for ($i = 0; $i < 5; $i++) { if ($i == 1) { continue; } if ($i == 3) { break; } echo $i; } ?>";
        assert_eq!(execute(source).unwrap(), "02");
    }
    #[test]
    fn dynamic_object_properties_can_be_assigned() {
        let source = "<?php class Bag {} $bag = new Bag(); $property = 'answer'; $bag->{$property} = 42; echo $bag->answer; ?>";
        assert_eq!(execute(source).unwrap(), "42");
    }
    #[test]
    fn regex_replace_callback_can_invoke_php_closures() {
        let source = "<?php echo preg_replace_callback('#(a)#', function ($matches) { return strtoupper($matches[1]); }, 'a'); ?>";
        assert_eq!(execute(source).unwrap(), "A");
    }

    #[test]
    fn echo_string() {
        assert_eq!(execute("<?php echo 'hello'; ?>").unwrap(), "hello");
    }
    #[test]
    fn variables_and_math() {
        assert_eq!(execute("<?php $x = 6 * 7; echo $x; ?>").unwrap(), "42");
    }
    #[test]
    fn concatenation() {
        assert_eq!(execute("<?php echo 'Rust' . 'PHP'; ?>").unwrap(), "RustPHP");
    }
    #[test]
    fn if_else_and_comparisons() {
        assert_eq!(
            execute(
                "<?php $n = 42; if ($n >= 40 && $n < 50) { echo 'pass'; } else { echo 'fail'; } ?>"
            )
            .unwrap(),
            "pass"
        );
    }
    #[test]
    fn php_loose_boolean_comparison() {
        assert_eq!(
            execute("<?php $score = 42; if (!$score == 0) { echo 'yes'; } ?>").unwrap(),
            "yes"
        );
    }
    #[test]
    fn truthy_and_not() {
        assert_eq!(
            execute("<?php if (!false) { echo 'yes'; } ?>").unwrap(),
            "yes"
        );
    }
    #[test]
    fn comma_echo() {
        assert_eq!(execute("<?php echo 'a', 'b', 3; ?>").unwrap(), "ab3");
    }
    #[test]
    fn while_loop() {
        assert_eq!(
            execute("<?php $i = 0; while ($i < 4) { echo $i; $i = $i + 1; } ?>").unwrap(),
            "0123"
        );
    }
    #[test]
    fn for_loop() {
        assert_eq!(
            execute("<?php for ($i = 1; $i <= 5; $i = $i + 1) { echo $i; } ?>").unwrap(),
            "12345"
        );
    }
    #[test]
    fn bytecode_short_circuits_boolean_operators() {
        let source = "<?php false && $missing; true || $missing; echo 'ok'; ?>";
        let code = compile(source).unwrap();
        assert_eq!(Vm::new().run(&code).unwrap(), "ok");
    }
    #[test]
    fn bytecode_matches_interpreter() {
        let source =
            "<?php $i=0; while ($i<4) { if ($i==2) { echo 'X'; } else { echo $i; } $i=$i+1; } ?>";
        let code = compile(source).unwrap();
        assert_eq!(Vm::new().run(&code).unwrap(), execute(source).unwrap());
    }
    #[test]
    fn builtin_string_functions_work_in_both_engines() {
        let source = r#"<?php
            echo strlen("RustPHP"), "|";
            echo strtoupper("hello"), "|";
            echo strtolower("RUST"), "|";
            echo trim("  clean  "), "|";
        ?>"#;
        let expected = "7|HELLO|rust|clean|";
        assert_eq!(execute(source).unwrap(), expected);
        assert_eq!(Vm::new().run(&compile(source).unwrap()).unwrap(), expected);
    }
    #[test]
    fn builtin_numeric_functions_work_in_both_engines() {
        let source = "<?php echo abs(-12), '|', round(3.6); ?>";
        assert_eq!(execute(source).unwrap(), "12|4");
        assert_eq!(Vm::new().run(&compile(source).unwrap()).unwrap(), "12|4");
    }
    #[test]
    fn user_defined_function_returns_value() {
        let source = r#"<?php
            function greet($name) { return "Hello, " . $name . "!"; }
            echo greet("RustPHP");
        ?>"#;
        assert_eq!(execute(source).unwrap(), "Hello, RustPHP!");
    }
    #[test]
    fn user_functions_have_local_parameters() {
        let source = r#"<?php
            $name = "outside";
            function identify($name) { return strtoupper($name); }
            echo identify("inside"), "|", $name;
        ?>"#;
        assert_eq!(execute(source).unwrap(), "INSIDE|outside");
    }
    #[test]
    fn function_without_return_is_null() {
        let source = r#"<?php function nothing() { echo "side"; } echo nothing(); ?>"#;
        assert_eq!(execute(source).unwrap(), "side");
    }
    #[test]
    fn arrays_support_literals_indexing_and_count() {
        let source = r#"<?php
            $users = ["Alex", "Max", "John"];
            echo count($users), "|", $users[0], "|", $users[2];
        ?>"#;
        assert_eq!(execute(source).unwrap(), "3|Alex|John");
    }
    #[test]
    fn arrays_support_append_and_index_assignment() {
        let source = r#"<?php
            $items = ["first"];
            $items[1] = "second";
            $items[] = "third";
            echo count($items), ":", $items[0], $items[1], $items[2];
        ?>"#;
        assert_eq!(execute(source).unwrap(), "3:firstsecondthird");
    }
    #[test]
    fn foreach_iterates_array_values() {
        let source = r#"<?php
            $users = ["Alex", "Max", "John"];
            foreach ($users as $user) { echo $user, "|"; }
        ?>"#;
        assert_eq!(execute(source).unwrap(), "Alex|Max|John|");
    }
    #[test]
    fn arrays_run_in_both_engines() {
        let source = r#"<?php
            $items = ["one", "two"];
            $items[] = "three";
            $items[1] = "TWO";
            echo count($items), ":", $items[0], "|", $items[1], "|", $items[2];
        ?>"#;
        let expected = "3:one|TWO|three";
        assert_eq!(execute(source).unwrap(), expected);
        assert_eq!(Vm::new().run(&compile(source).unwrap()).unwrap(), expected);
    }
    #[test]
    fn foreach_runs_in_both_engines() {
        let source = r#"<?php
            $items = ["a", "b", "c"];
            foreach ($items as $item) { echo $item; }
        ?>"#;
        assert_eq!(execute(source).unwrap(), "abc");
        assert_eq!(Vm::new().run(&compile(source).unwrap()).unwrap(), "abc");
    }
    #[test]
    fn get_superglobal_and_htmlspecialchars_work() {
        let source = r#"<?php echo htmlspecialchars($_GET["name"]); ?>"#;
        let tokens = lex(source).unwrap();
        let statements = Parser::new(tokens).parse().unwrap();
        let mut params = HashMap::new();
        params.insert("name".to_string(), "<script>".to_string());
        assert_eq!(
            Runtime::with_request(params, HashMap::new())
                .run(&statements)
                .unwrap(),
            "&lt;script&gt;"
        );
    }

    #[test]
    fn post_superglobal_is_available_to_php_scripts() {
        let source = r#"<?php echo htmlspecialchars($_POST["message"]); ?>"#;
        let statements = Parser::new(lex(source).unwrap()).parse().unwrap();
        let mut post = HashMap::new();
        post.insert("message".to_string(), "<b>hello</b>".to_string());
        assert_eq!(
            Runtime::with_request(HashMap::new(), post)
                .run(&statements)
                .unwrap(),
            "&lt;b&gt;hello&lt;/b&gt;"
        );
    }

    #[test]
    fn type_checking_builtins_work_in_both_engines() {
        let source = r#"<?php
            echo is_string("hello"), "|";
            echo is_bool(true), "|";
            echo is_null(null), "|";
            echo is_array([1, 2]), "|";
            echo is_numeric("12.5"), "|";
            echo is_numeric("hello"), "|";
            echo is_numeric("NaN");
        ?>"#;
        let expected = "1|1|1|1|1||";
        assert_eq!(execute(source).unwrap(), expected);
        assert_eq!(Vm::new().run(&compile(source).unwrap()).unwrap(), expected);
    }

    #[test]
    fn htmlspecialchars_works_in_both_engines() {
        let source = r#"<?php echo htmlspecialchars("<b title='x'>&"); ?>"#;
        let expected = "&lt;b title=&#039;x&#039;&gt;&amp;";
        assert_eq!(execute(source).unwrap(), expected);
        assert_eq!(Vm::new().run(&compile(source).unwrap()).unwrap(), expected);
    }

    #[test]
    fn unknown_function_is_reported() {
        assert!(
            execute("<?php missing_function(); ?>")
                .unwrap_err()
                .contains("undefined function")
        );
    }
}