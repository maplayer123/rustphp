<?php
echo '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Examples - RustPHP</title></head><body>';
echo '<h1>Examples</h1>';
echo '<nav><a href="/">Home</a> | <a href="/about">About</a> | <a href="/features">Features</a> | <a href="/examples">Examples</a></nav><hr>';
echo '<p>Two tiny scripts that run on the current interpreter:</p>';
echo '<h2>1. Hello world</h2><pre><code>&lt;?php
echo "Hello from RustPHP!";
?&gt;</code></pre>';
echo '<p><a href="/demo/hello">Run hello world</a></p>';
echo '<h2>2. Arrays and foreach</h2><pre><code>&lt;?php
$tools = ["lexer", "parser", "interpreter"];
foreach ($tools as $tool) {
    echo $tool . PHP_EOL;
}
?&gt;</code></pre>';
echo '<p><a href="/demo/arrays">Run array example</a></p>';
echo '</body></html>';