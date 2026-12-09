<?php
echo '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>About RustPHP</title></head><body>';
echo '<h1>About</h1>';
echo '<nav><a href="/">Home</a> | <a href="/about">About</a> | <a href="/features">Features</a> | <a href="/examples">Examples</a></nav><hr>';
echo '<p>RustPHP is an experimental interpreter for a growing subset of PHP, written in Rust.</p>';
echo '<p>This is not the official PHP engine and it cannot run every PHP project. It is a learning project built one feature at a time.</p>';
echo '<h2>How it works</h2>';
echo '<ol><li>The lexer turns source code into tokens.</li><li>The parser builds an abstract syntax tree.</li><li>The interpreter runs that tree.</li><li>A separate compiler can turn supported code into bytecode for the VM.</li></ol>';
echo '<p>The project is mainly about experimenting with language design, interpreters, bytecode and Rust.</p>';
echo '</body></html>';