<?php
$features = [
    "Variables and basic types",
    "Strings and numbers",
    "Arithmetic and comparisons",
    "if / else, while and for",
    "Arrays and foreach",
    "User-defined functions in the interpreter",
    "Several built-in string and numeric functions",
    "AST interpreter and bytecode VM",
    "Small HTTP development server",
    "Basic GET parameters"
];
echo '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Features - RustPHP</title></head><body>';
echo '<h1>Features</h1>';
echo '<nav><a href="/">Home</a> | <a href="/about">About</a> | <a href="/features">Features</a> | <a href="/examples">Examples</a></nav><hr>';
echo '<p>Things that currently work:</p><ul>';
foreach ($features as $feature) {
    echo '<li>' . htmlspecialchars($feature) . '</li>';
}
echo '</ul>';
echo '<p>There is still a lot missing. Classes, namespaces, Composer, extensions and much of the PHP standard library are not implemented.</p>';
echo '</body></html>';